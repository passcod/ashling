import { Tokenizer } from "@huggingface/tokenizers";
import type { InferenceSession, Tensor } from "onnxruntime-web/webgpu";
import * as ort from "onnxruntime-web/webgpu";
import { RATE } from "../listening/sound.js";
import { keepAwake } from "./awake.js";
import { largest, toHalves } from "./half.js";
import { BANDS, embeddings, features } from "./mel.js";
import { pieces } from "./pieces.js";
import type { Files } from "./store.js";

/** How much of the prompt to read at once. The answer after each token of it takes 300 kB. */
const AT_ONCE = 128;
/** The most tokens to write for each second of sound, and besides. */
const PER_SECOND = 12;
const BESIDES = 24;
/** How many tokens to write before telling what they say. */
const TELL = 8;
/** How often something has to be repeated for the model to be stuck, and the longest it can be. */
const STUCK = 8;
const LONGEST = 20;

interface Shape {
  decoder: { head_size: number; num_hidden_layers: number; num_key_value_heads: number };
}

type Cache = Record<string, Tensor>;

function floats(tensor: Tensor): Float32Array {
  return tensor.data as Float32Array;
}

/** The bits of a tensor of 16-bit floats, whichever kind of array it came in. */
function halves(tensor: Tensor): Uint16Array {
  const { buffer, byteOffset, length } = tensor.data as Uint16Array;
  return new Uint16Array(buffer, byteOffset, length);
}

/** How many of the last tokens only repeat those before them, if the model is stuck on them. */
export function repeated(tokens: number[]): number {
  for (let length = 1; length <= LONGEST; length += 1) {
    const all = length * STUCK;
    if (tokens.length < all) return 0;
    const tail = tokens.slice(-all);
    if (tail.every((token, i) => token === tail[i % length])) return all - length;
  }
  return 0;
}

/** Qwen3-ASR, running on the graphics processor. */
export class Qwen {
  private readonly end: Set<number>;

  private constructor(
    private readonly audio: InferenceSession,
    private readonly embed: InferenceSession,
    private readonly language: InferenceSession,
    private readonly shape: Shape["decoder"],
    private readonly tokens: Tokenizer,
  ) {
    this.end = new Set(["<|im_end|>", "<|endoftext|>"].flatMap((token) => this.encode(token)));
  }

  /** `loading` is told which part is being loaded, from 1. */
  static async load(files: Files, loading: (part: number) => void): Promise<Qwen> {
    const json = async (name: string) => JSON.parse(await (await files(name)).text());
    const bytes = async (name: string) => new Uint8Array(await (await files(name)).arrayBuffer());
    const { model } = (await json("lm/genai_config.json")) as { model: Shape };
    const layers = Array.from({ length: model.decoder.num_hidden_layers }, (_, i) => i);
    const gpu = { executionProviders: ["webgpu"] };
    // One at a time, as each is in memory twice while it's loaded.
    loading(1);
    const audio = await ort.InferenceSession.create(await bytes("audio.onnx"), gpu);
    // There's only a device once something is loaded on it.
    keepAwake((await ort.env.webgpu.device) as Parameters<typeof keepAwake>[0]);
    loading(2);
    const embed = await ort.InferenceSession.create(await bytes("embed.onnx"), gpu);
    loading(3);
    const language = await ort.InferenceSession.create(await bytes("lm/model.onnx"), {
      ...gpu,
      externalData: [{ path: "model.onnx.data", data: await files("lm/model.onnx.data") }],
      preferredOutputLocation: Object.fromEntries([
        ["logits", "cpu"],
        ...layers.flatMap((i) => [
          [`present.${i}.key`, "gpu-buffer"],
          [`present.${i}.value`, "gpu-buffer"],
        ]),
      ]) as Record<string, "cpu" | "gpu-buffer">,
    });
    const tokens = new Tokenizer(await json("tokenizer.json"), await json("tokenizer_config.json"));
    return new Qwen(audio, embed, language, model.decoder, tokens);
  }

  async release(): Promise<void> {
    await Promise.all([this.audio, this.embed, this.language].map((session) => session.release()));
  }

  /**
   * What is said in sound, at `RATE`, or nothing once it isn't `wanted` any more.
   * `heard` is told what that is so far, and how many samples are done.
   */
  async transcribe(
    sound: Int16Array<ArrayBuffer>,
    names: string,
    wanted: () => boolean,
    heard: (text: string, through: number) => void,
  ): Promise<string | undefined> {
    const texts: string[] = [];
    const joined = (more = "") => [...texts, more].filter(Boolean).join(" ");
    let through = 0;
    heard("", 0);
    for (const piece of pieces(sound)) {
      // oxlint-disable-next-line no-await-in-loop -- there's only one graphics processor
      const text = await this.hear(piece, names, wanted, (more) => heard(joined(more), through));
      if (text === undefined) return undefined;
      texts.push(text);
      through += piece.length;
      heard(joined(), through);
    }
    return joined();
  }

  private encode(text: string): number[] {
    return this.tokens.encode(text, { add_special_tokens: false }).ids;
  }

  private decode(tokens: number[]): string {
    return this.tokens.decode(tokens, { skip_special_tokens: true }).trim();
  }

  private async lookUp(tokens: number[]): Promise<Float32Array> {
    const ids = new ort.Tensor("int64", BigInt64Array.from(tokens, BigInt), [1, tokens.length]);
    const { embeds } = await this.embed.run({ input_ids: ids });
    return floats(embeds!);
  }

  private async hear(
    sound: Int16Array,
    names: string,
    wanted: () => boolean,
    tell: (text: string) => void,
  ): Promise<string | undefined> {
    const { values, frames, valid } = features(sound);
    const { audio_embeds: heard } = await this.audio.run({
      input_features: new ort.Tensor("float32", values, [1, BANDS, frames]),
      valid_frames: new ort.Tensor("int64", BigInt64Array.of(BigInt(valid)), [1]),
    });
    const [, count, width] = heard!.dims as [number, number, number];
    const said = floats(heard!).subarray(0, Math.min(count, embeddings(valid)) * width);

    const expected = names
      .split("\n")
      .map((name) => name.replaceAll(/[<>|]/g, "").trim())
      .filter(Boolean)
      .join(", ");
    const before = await this.lookUp(
      this.encode(`<|im_start|>system\n${expected}<|im_end|>\n<|im_start|>user\n<|audio_start|>`),
    );
    const after = await this.lookUp(
      this.encode("<|audio_end|><|im_end|>\n<|im_start|>assistant\nlanguage English<asr_text>"),
    );
    const prompt = new Float32Array(before.length + said.length + after.length);
    prompt.set(before);
    prompt.set(said, before.length);
    prompt.set(after, before.length + said.length);

    const most = Math.ceil((sound.length / RATE) * PER_SECOND) + BESIDES;
    const written = await this.write(prompt, width, most, wanted, (tokens) =>
      tell(this.decode(tokens)),
    );
    return written && this.decode(written);
  }

  /** The tokens that follow a prompt. */
  private async write(
    prompt: Float32Array,
    width: number,
    most: number,
    wanted: () => boolean,
    tell: (tokens: number[]) => void,
  ): Promise<number[] | undefined> {
    const { head_size: size, num_hidden_layers: layers, num_key_value_heads: heads } = this.shape;
    let cache: Cache = {};
    for (let i = 0; i < layers; i += 1) {
      for (const part of ["key", "value"]) {
        const empty = new ort.Tensor("float16", new Uint16Array(0), [1, heads, 0, size]);
        cache[`past_key_values.${i}.${part}`] = empty;
      }
    }
    const written: number[] = [];
    let input = prompt;
    let [read, at] = [0, 0];
    try {
      for (;;) {
        if (!wanted()) return undefined;
        // The last of the prompt goes by itself, so that there's just its answer to look through.
        const left = input.length / width - at;
        const count = left > 1 ? Math.min(AT_ONCE, left - 1) : 1;
        const embeds = toHalves(input.subarray(at * width, (at + count) * width));
        read += count;
        // oxlint-disable-next-line no-await-in-loop -- each goes on from the one before
        const { logits, ...present } = await this.language.run({
          ...cache,
          inputs_embeds: new ort.Tensor("float16", embeds, [1, count, width]),
          attention_mask: new ort.Tensor("int64", new BigInt64Array(read).fill(1n), [1, read]),
        });
        for (const tensor of Object.values(cache)) tensor.dispose();
        cache = Object.fromEntries(
          Object.entries(present).map(([name, t]) => [
            name.replace("present", "past_key_values"),
            t,
          ]),
        );
        at += count;
        if (at < input.length / width) continue;

        const token = largest(halves(logits!));
        if (this.end.has(token) || written.length >= most) return written;
        written.push(token);
        if (written.length % TELL === 0) tell(written);
        const stuck = repeated(written);
        if (stuck > 0) return written.slice(0, -stuck);
        // oxlint-disable-next-line no-await-in-loop -- as above
        input = await this.lookUp([token]);
        at = 0;
      }
    } finally {
      for (const tensor of Object.values(cache)) tensor.dispose();
    }
  }
}
