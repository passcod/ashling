import type { Tokenizer } from "@huggingface/tokenizers";
import type { InferenceSession, Tensor } from "onnxruntime-web/webgpu";
import * as ort from "onnxruntime-web/webgpu";
import { withoutEcho } from "./echo.js";
import { largest, toHalves } from "./half.js";
import { embeddings, features } from "./qwen-features.js";
import { Runner, json, session, tokenizer } from "./runner.js";
import { BANDS } from "./spectrum.js";
import type { Files } from "./store.js";

/** How much of the prompt to read at once. The answer after each token of it takes 300 kB. */
const AT_ONCE = 128;

interface Shape {
  head_size: number;
  num_hidden_layers: number;
  num_key_value_heads: number;
}

function floats(tensor: Tensor): Float32Array {
  return tensor.data as Float32Array;
}

/** The bits of a tensor of 16-bit floats, whichever kind of array it came in. */
function halves(tensor: Tensor): Uint16Array {
  const { buffer, byteOffset, length } = tensor.data as Uint16Array;
  return new Uint16Array(buffer, byteOffset, length);
}

/** The names to expect, one to a line, without what has a meaning in a prompt. */
function listed(names: string): string[] {
  return names
    .split("\n")
    .map((name) => name.replaceAll(/[<>|]/g, "").trim())
    .filter(Boolean);
}

/** Qwen3-ASR: a language model that is given what was said in place of some of its prompt. */
export class Qwen extends Runner {
  static readonly parts = 3;
  protected readonly most = 40;
  protected readonly look = 15;
  private readonly end: Set<number>;

  private constructor(
    private readonly audio: InferenceSession,
    private readonly embed: InferenceSession,
    private readonly language: InferenceSession,
    private readonly shape: Shape,
    tokens: Tokenizer,
  ) {
    super([audio, embed, language], tokens);
    this.end = new Set(["<|im_end|>", "<|endoftext|>"].flatMap((token) => this.encode(token)));
  }

  static async load(files: Files, loading: (part: number) => void): Promise<Qwen> {
    const { model } = (await json(files, "lm/genai_config.json")) as { model: { decoder: Shape } };
    const layers = Array.from({ length: model.decoder.num_hidden_layers }, (_, i) => i);
    // One at a time, as each is in memory twice while it's loaded.
    loading(1);
    const audio = await session(files, "audio.onnx");
    loading(2);
    const embed = await session(files, "embed.onnx");
    loading(3);
    const language = await session(files, "lm/model.onnx", {
      weights: "lm/model.onnx.data",
      stays: layers.flatMap((i) => [`present.${i}.key`, `present.${i}.value`]),
    });
    return new Qwen(audio, embed, language, model.decoder, await tokenizer(files));
  }

  private encode(text: string): number[] {
    return this.tokens.encode(text, { add_special_tokens: false }).ids;
  }

  private async lookUp(tokens: number[]): Promise<Float32Array> {
    const ids = new ort.Tensor("int64", BigInt64Array.from(tokens, BigInt), [1, tokens.length]);
    const { embeds } = await this.embed.run({ input_ids: ids });
    return floats(embeds!);
  }

  protected override cleaned(text: string, names: string): string {
    return withoutEcho(text, listed(names));
  }

  protected async hear(
    sound: Int16Array,
    names: string,
    take: (token: number | undefined) => boolean,
  ): Promise<void> {
    const { values, frames, valid } = features(sound);
    const { audio_embeds: heard } = await this.audio.run({
      input_features: new ort.Tensor("float32", values, [1, BANDS, frames]),
      valid_frames: new ort.Tensor("int64", BigInt64Array.of(BigInt(valid)), [1]),
    });
    const [, count, width] = heard!.dims as [number, number, number];
    const said = floats(heard!).subarray(0, Math.min(count, embeddings(valid)) * width);

    const expected = listed(names).join(", ");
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
    await this.write(prompt, width, take);
  }

  /** Gives the tokens that follow a prompt. */
  private async write(
    prompt: Float32Array,
    width: number,
    take: (token: number | undefined) => boolean,
  ): Promise<void> {
    const { head_size: size, num_hidden_layers: layers, num_key_value_heads: heads } = this.shape;
    let cache: Record<string, Tensor> = {};
    for (let i = 0; i < layers; i += 1) {
      for (const part of ["key", "value"]) {
        const empty = new ort.Tensor("float16", new Uint16Array(0), [1, heads, 0, size]);
        cache[`past_key_values.${i}.${part}`] = empty;
      }
    }
    let input = prompt;
    let [read, at] = [0, 0];
    try {
      for (;;) {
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
        if (at < input.length / width) {
          if (!take(undefined)) return;
          continue;
        }

        const token = largest(halves(logits!));
        if (this.end.has(token) || !take(token)) return;
        // oxlint-disable-next-line no-await-in-loop -- as above
        input = await this.lookUp([token]);
        at = 0;
      }
    } finally {
      for (const tensor of Object.values(cache)) tensor.dispose();
    }
  }
}
