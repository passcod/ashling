import { Tokenizer } from "@huggingface/tokenizers";
import type { InferenceSession } from "onnxruntime-web/webgpu";
import * as ort from "onnxruntime-web/webgpu";
import { RATE } from "../listening/sound.js";
import { keepAwake } from "./awake.js";
import { pieces } from "./pieces.js";
import { spoken, threshold } from "./speech.js";
import type { Files } from "./store.js";

/** The most tokens to write for each second of sound, and besides. */
const PER_SECOND = 12;
const BESIDES = 24;
/** How many tokens to write before telling what they say. */
const TELL = 8;
/** How often something has to be repeated for the model to be stuck, and the longest it can be. */
const STUCK = 8;
const LONGEST = 20;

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

export function json(files: Files, name: string): Promise<unknown> {
  return files(name).then(async (file) => JSON.parse(await file.text()));
}

export async function tokenizer(files: Files): Promise<Tokenizer> {
  const [tokens, config] = [
    await json(files, "tokenizer.json"),
    await json(files, "tokenizer_config.json"),
  ];
  return new Tokenizer(tokens as object, config as object);
}

/**
 * Loads a part of a model, on the graphics processor unless it's better off without, with the
 * weights beside it if it has any.
 */
export async function session(
  files: Files,
  name: string,
  {
    on = "webgpu",
    weights,
    stays = [],
  }: { on?: "webgpu" | "wasm"; weights?: string; stays?: string[] } = {},
): Promise<InferenceSession> {
  const graph = new Uint8Array(await (await files(name)).arrayBuffer());
  const loaded = await ort.InferenceSession.create(graph, {
    executionProviders: [on],
    externalData: weights
      ? [{ path: weights.slice(weights.lastIndexOf("/") + 1), data: await files(weights) }]
      : [],
    // What isn't read here needn't leave the graphics processor.
    preferredOutputLocation: Object.fromEntries(stays.map((output) => [output, "gpu-buffer"])),
  });
  if (on === "wasm") return loaded;
  // There's only a device once something is loaded on it.
  keepAwake((await ort.env.webgpu.device) as Parameters<typeof keepAwake>[0]);
  return loaded;
}

/** A model that turns sound into tokens. */
export abstract class Runner {
  /** The most sound to recognise at once, in seconds, and how far back to look for where to cut. */
  protected abstract readonly most: number;
  protected abstract readonly look: number;

  protected constructor(
    private readonly sessions: InferenceSession[],
    protected readonly tokens: Tokenizer,
  ) {}

  async release(): Promise<void> {
    await Promise.all(this.sessions.map((loaded) => loaded.release()));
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
    const enough = threshold(sound);
    for (const part of pieces(sound, this.most, this.look)) {
      const piece = spoken(part, enough);
      if (!piece) {
        through += part.length;
        heard(joined(), through);
        continue;
      }
      const most = Math.ceil((piece.length / RATE) * PER_SECOND) + BESIDES;
      const written: number[] = [];
      let unwanted = false;
      // oxlint-disable-next-line no-await-in-loop -- there's only one graphics processor
      await this.hear(piece, names, (token) => {
        unwanted = !wanted();
        if (unwanted) return false;
        if (token === undefined) return true;
        written.push(token);
        if (written.length % TELL === 0)
          heard(joined(this.cleaned(this.decode(written), names)), through);
        const stuck = repeated(written);
        written.length -= stuck;
        return stuck === 0 && written.length < most;
      });
      if (unwanted) return undefined;
      texts.push(this.cleaned(this.decode(written), names));
      through += part.length;
      heard(joined(), through);
    }
    return joined();
  }

  /**
   * Gives each token that is heard to `take`, or none after a step that didn't make one, for as
   * long as it returns true.
   */
  protected abstract hear(
    sound: Int16Array,
    names: string,
    take: (token: number | undefined) => boolean,
  ): Promise<void>;

  /** What was heard, without what the model made of anything else than the sound. */
  protected cleaned(text: string, _names: string): string {
    return text;
  }

  private decode(tokens: number[]): string {
    if (tokens.length === 0) return "";
    return this.tokens.decode(tokens, { skip_special_tokens: true }).trim();
  }
}
