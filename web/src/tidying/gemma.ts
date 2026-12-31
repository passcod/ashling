import type { Tokenizer } from "@huggingface/tokenizers";
import type { InferenceSession, Tensor } from "onnxruntime-web/webgpu";
import * as ort from "onnxruntime-web/webgpu";
import { fromHalf, largest } from "../recognition/half.js";
import { json, repeated, session, tokenizer } from "../recognition/runner.js";
import type { AsideKind } from "../pkg/ashling_wasm.js";
import type { Files } from "../recognition/store.js";
import { Edits } from "./edits.js";
import { faithful } from "./faithful.js";
import { prompt, reworkPrompt, sections } from "./prompt.js";
import { KINDS, LETTERS, passages, question } from "./sorting.js";
import { Table } from "./table.js";
import { type Place, outputs, places } from "./weights.js";

const EMBED = "onnx/embed_tokens_q4f16.onnx";
const DECODER = "onnx/decoder_model_merged_q4f16.onnx";
const TABLE = "model_embed_tokens_weight";
const TABLE_BY_LAYER = "model_embed_tokens_per_layer_weight";

/** How much of the prompt to read at once. */
const AT_ONCE = 128;
/** How many of the likeliest tokens to look through for one that may come next. */
const LIKELIEST = 24;
/**
 * How much likelier than it seems to take a name to be in place of a word with a capital, and a
 * quotation mark, as the model holds on to what was heard. More makes names of words that aren't.
 */
const NAME = 6;
const QUOTE = { open: 3, close: 0, again: 0 };
/** How much likelier than it seems to take a sentence to be the text itself, to be on the safe side. */
const STORY = 0;
/** How many tokens before a new one decide how it's written. */
const CONTEXT = 4;

/** How many more tokens than what was said has it can be reworked to, and how often to tell how far it is. */
const SPARE = 40;
const TELL = 8;

interface Shape {
  hidden_size: number;
  hidden_size_per_layer_input: number;
  num_hidden_layers: number;
}

type Cache = Record<string, Tensor>;

/** Where the largest of some 16-bit floats are, from their bits, the largest first. */
export function likeliest(halves: Uint16Array, count: number): number[] {
  const order = (i: number) => (halves[i]! & 0x8000 ? -(halves[i]! & 0x7fff) : halves[i]!);
  const found: number[] = [];
  let least = -Infinity;
  for (let i = 0; i < halves.length; i += 1) {
    const here = order(i);
    if (found.length === count && here <= least) continue;
    let at = found.length;
    while (at > 0 && order(found[at - 1]!) < here) at -= 1;
    found.splice(at, 0, i);
    if (found.length > count) found.pop();
    least = order(found.at(-1)!);
  }
  return found;
}

/** Gemma 4: a language model, which only gets to choose between permitted changes to a text. */
export class Gemma {
  static readonly parts = 2;
  private readonly end: Set<number>;

  private constructor(
    private readonly table: Table,
    private readonly byLayer: Table,
    private readonly language: InferenceSession,
    private readonly shape: Shape,
    private readonly tokens: Tokenizer,
  ) {
    this.end = new Set(["<turn|>", "<eos>"].flatMap((token) => this.encode(token)));
  }

  static async load(files: Files, loading: (part: number) => void): Promise<Gemma> {
    const { text_config: shape } = (await json(files, "config.json")) as { text_config: Shape };
    loading(1);
    const read = async (name: string) => new Uint8Array(await (await files(name)).arrayBuffer());
    const found = places(await read(EMBED));
    const rows = await files(`${EMBED}_data`);
    const place = (name: string): Place => {
      const at = found.get(name);
      if (!at) throw new Error(`The model has no ${name}.`);
      return at;
    };
    const table = (name: string, width: number, each: number) =>
      new Table(
        rows,
        place(`${name}_quant`),
        place(`${name}_scales`),
        place(`${name}_zp`),
        width,
        Math.sqrt(each),
      );
    const { hidden_size: width, hidden_size_per_layer_input: each } = shape;
    const all = each * shape.num_hidden_layers;
    const tokens = await tokenizer(files);
    loading(2);
    const language = await session(files, DECODER, {
      weights: `${DECODER}_data`,
      stays: outputs(await read(DECODER)).filter((name) => name.startsWith("present")),
    });
    return new Gemma(
      table(TABLE, width, width),
      table(TABLE_BY_LAYER, all, each),
      language,
      shape,
      tokens,
    );
  }

  async release(): Promise<void> {
    await this.language.release();
  }

  private encode(text: string): number[] {
    return this.tokens.encode(text, { add_special_tokens: false }).ids;
  }

  private decode(tokens: number[]): string {
    return tokens.length > 0 ? this.tokens.decode(tokens, { skip_special_tokens: false }) : "";
  }

  // spec: DIC#tidying-with-a-model
  /**
   * A text with its quotation marks, names and stray stops seen to, and otherwise as it was.
   * `through` is told how much of it is done, in characters.
   */
  tidy(text: string, names: string[], through: (done: number) => void): Promise<string> {
    return this.each(text, through, async (section, written) => {
      const edits = new Edits(section, names);
      const tokens: number[] = [];
      await this.write(prompt(section, names), (bits) => {
        const next = this.choose(bits, edits, tokens);
        tokens.push(...next);
        written(edits.written.length);
        return next;
      });
      return edits.written;
    });
  }

  // spec: DIC#reworking-with-a-model
  /**
   * What was said as its author would have typed it, freely written, and how many parts of it were
   * left as they were, as too much of what was made of them wasn't theirs. `through` is told how much of it is done, in characters.
   */
  async rework(
    text: string,
    names: string[],
    through: (done: number) => void,
  ): Promise<{ text: string; left: number }> {
    let left = 0;
    const reworked = await this.each(text, through, async (section, written) => {
      const most = this.encode(section).length + SPARE;
      const tokens: number[] = [];
      let ended = false;
      await this.write(reworkPrompt(section, names), (bits) => {
        const token = largest(bits);
        ended = this.end.has(token);
        if (ended || tokens.length === most) return [];
        tokens.push(token);
        if (repeated(tokens) > 0) return [];
        if (tokens.length % TELL === 0) written(this.decode(tokens).length);
        return [token];
      });
      const made = this.decode(tokens)
        .trim()
        .replaceAll(/\s*\n\s*/gu, "\n");
      if (ended && faithful(section, made)) return made;
      left += 1;
      return section;
    });
    return { text: reworked, left };
  }

  // spec: DIC#what-isnt-the-text
  /**
   * The kind of each sentence from `start` on, or nothing for those of the text itself. The ones
   * before are only to go by. `through` is told how many are done.
   */
  async sort(
    sentences: string[],
    start: number,
    through: (done: number) => void,
  ): Promise<(AsideKind | undefined)[]> {
    const letters = [...LETTERS].map((letter) => this.encode(letter)[0]!);
    const kinds: (AsideKind | undefined)[] = [];
    for (const { prompt: asked, asked: numbers } of passages(sentences, start)) {
      // oxlint-disable no-await-in-loop -- there's only one graphics processor
      const read = this.encode(asked);
      const { cache } = await this.read(read, 0, this.empty());
      try {
        for (const i of numbers) {
          const after = await this.read(
            this.encode(question(i, sentences[i]!)),
            read.length,
            cache,
            true,
          );
          for (const tensor of Object.values(after.cache)) tensor.dispose();
          const scores = letters.map((l, k) => fromHalf(after.bits[l]!) + (k === 0 ? STORY : 0));
          kinds.push(KINDS[scores.indexOf(Math.max(...scores))]![0]);
          through(kinds.length);
        }
      } finally {
        for (const tensor of Object.values(cache)) tensor.dispose();
      }
      // oxlint-enable no-await-in-loop
    }
    return kinds;
  }

  /** Changes a text a section at a time, each apart from the space after it. */
  private async each(
    text: string,
    through: (done: number) => void,
    change: (section: string, written: (length: number) => void) => Promise<string>,
  ): Promise<string> {
    let tidied = "";
    let done = 0;
    for (const section of sections(text)) {
      const body = section.trimEnd();
      if (body) {
        const before = done;
        // oxlint-disable-next-line no-await-in-loop -- there's only one graphics processor
        tidied += await change(body, (written) => through(before + Math.min(body.length, written)));
      }
      tidied += section.slice(body.length);
      done += section.length;
      through(done);
    }
    return tidied;
  }

  /** Goes on from a prompt with the tokens that `next` makes of what follows, until it's none. */
  private async write(asked: string, next: (bits: Uint16Array) => number[]): Promise<void> {
    let cache = this.empty();
    let done = 0;
    let input = this.encode(asked);
    try {
      for (;;) {
        // oxlint-disable-next-line no-await-in-loop -- each goes on from the one before
        const read = await this.read(input, done, cache);
        cache = read.cache;
        done += input.length;
        input = next(read.bits);
        if (input.length === 0) return;
      }
    } finally {
      for (const tensor of Object.values(cache)) tensor.dispose();
    }
  }

  /**
   * Reads tokens after `done` others, whose cache it lets go of unless it's to `keep` it. Gives what
   * it makes of the token after them, as the bits of 16-bit floats.
   */
  private async read(
    tokens: number[],
    done: number,
    cache: Cache,
    keep = false,
  ): Promise<{ bits: Uint16Array; cache: Cache }> {
    let latest = cache;
    let logits: Tensor | undefined;
    for (let at = 0; at < tokens.length; at += AT_ONCE) {
      logits?.dispose();
      const some = tokens.slice(at, at + AT_ONCE);
      // oxlint-disable-next-line no-await-in-loop -- each goes on from the one before
      [logits, latest] = await this.step(some, done + at, latest, keep && at === 0);
    }
    const { buffer, byteOffset, length } = logits!.data as Uint16Array;
    return { bits: new Uint16Array(buffer, byteOffset, length), cache: latest };
  }

  /** The likeliest tokens to write next that make a permitted change, or none at the end. */
  private choose(bits: Uint16Array, edits: Edits, written: number[]): number[] {
    const context = written.slice(-CONTEXT);
    const before = this.decode(context);
    let best: { token: number; more: string; score: number } | undefined;
    const offered = edits.offers().map((name) => this.encode(name)[0]!);
    for (const token of new Set([...likeliest(bits, LIKELIEST), ...offered])) {
      let score = fromHalf(bits[token]!);
      if (this.end.has(token)) {
        if (edits.done && score > (best?.score ?? -Infinity)) best = { token, more: "", score };
        continue;
      }
      const after = this.decode([...context, token]);
      if (!after.startsWith(before)) continue;
      const more = after.slice(before.length);
      const outlook = edits.consider(more);
      if (!outlook) continue;
      const { replacing, quoting } = outlook;
      if (replacing && /^\p{Lu}/u.test(replacing)) score += NAME;
      if (quoting) score += QUOTE[quoting];
      if (score > (best?.score ?? -Infinity)) best = { token, more, score };
    }
    if (best && !best.more) return [];
    if (best && edits.take(best.more)) return [best.token];
    // It would rather do something else, so it gets the text as it is.
    const rest = edits.rest();
    if (!rest) return [];
    edits.take(rest);
    return this.encode(rest);
  }

  private empty(): Cache {
    return Object.fromEntries(
      this.language.inputMetadata
        .filter((input) => input.name.startsWith("past_key_values"))
        .map((input) => {
          const shape = input.isTensor ? input.shape : [];
          const [, heads, , size] = shape as [unknown, number, unknown, number];
          return [input.name, new ort.Tensor("float16", new Uint16Array(0), [1, heads, 0, size])];
        }),
    );
  }

  private async step(
    tokens: number[],
    read: number,
    cache: Cache,
    keep: boolean,
  ): Promise<[Tensor, Cache]> {
    const { hidden_size: width, hidden_size_per_layer_input: each } = this.shape;
    const [embeds, byLayer] = await Promise.all([
      this.table.lookUp(tokens),
      this.byLayer.lookUp(tokens),
    ]);
    const count = tokens.length;
    const all = read + count;
    const places64 = BigInt64Array.from(tokens, (_, i) => BigInt(read + i));
    const { logits, ...present } = await this.language.run({
      ...cache,
      inputs_embeds: new ort.Tensor("float32", embeds, [1, count, width]),
      per_layer_inputs: new ort.Tensor("float32", byLayer, [
        1,
        count,
        this.shape.num_hidden_layers,
        each,
      ]),
      attention_mask: new ort.Tensor("int64", new BigInt64Array(all).fill(1n), [1, all]),
      position_ids: new ort.Tensor("int64", places64, [1, count]),
      num_logits_to_keep: new ort.Tensor("int64", BigInt64Array.of(1n), []),
    });
    if (!keep) for (const tensor of Object.values(cache)) tensor.dispose();
    const next = Object.entries(present).map(([name, tensor]) => [
      name.replace("present", "past_key_values"),
      tensor,
    ]);
    return [logits!, Object.fromEntries(next) as Cache];
  }
}
