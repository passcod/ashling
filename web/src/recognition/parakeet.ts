import type { Tokenizer } from "@huggingface/tokenizers";
import type { InferenceSession, Tensor } from "onnxruntime-web/webgpu";
import * as ort from "onnxruntime-web/webgpu";
import { features } from "./nemo-features.js";
import { Runner, json, session, tokenizer } from "./runner.js";
import { BANDS } from "./spectrum.js";
import type { Files } from "./store.js";

/** How long to go on for before the worker looks at what else was asked of it, in milliseconds. */
const TURN = 30;

interface Shape {
  /** The token that says there's nothing more to write for now. */
  blank_token_id: number;
  vocab_size: number;
  /** How many steps of the sound each of the last answers moves on by. */
  durations: number[];
  /** The most tokens to write without moving on. */
  max_symbols_per_step: number;
  num_decoder_layers: number;
  decoder_hidden_size: number;
}

/** What was written so far, as the model remembers it. */
interface Memory {
  decoder_out: Tensor;
  h: Tensor;
  c: Tensor;
}

function largest(values: Float32Array): number {
  return values.reduce((most, value, i) => (value > values[most]! ? i : most), 0);
}

/**
 * Parakeet TDT: an encoder, and a small network that goes along what it made of the sound, telling
 * at each step what to write and how far to move on.
 */
export class Parakeet extends Runner {
  static readonly parts = 3;
  protected readonly most = 30;
  protected readonly look = 10;

  private constructor(
    private readonly encoder: InferenceSession,
    private readonly decoder: InferenceSession,
    private readonly joint: InferenceSession,
    private readonly shape: Shape,
    tokens: Tokenizer,
  ) {
    super([encoder, decoder, joint], tokens);
  }

  static async load(files: Files, loading: (part: number) => void): Promise<Parakeet> {
    const shape = (await json(files, "config.json")) as Shape;
    loading(1);
    const encoder = await session(files, "encoder.onnx");
    // These are run for every step and are tiny, so the way to the graphics processor and back
    // would take longer than they do.
    loading(2);
    const decoder = await session(files, "decoder.onnx", { on: "wasm" });
    loading(3);
    const joint = await session(files, "joint.onnx", { on: "wasm" });
    return new Parakeet(encoder, decoder, joint, shape, await tokenizer(files));
  }

  private async remember(token: number, before?: Memory): Promise<Memory> {
    const { num_decoder_layers: layers, decoder_hidden_size: size } = this.shape;
    const empty = () =>
      new ort.Tensor("float32", new Float32Array(layers * size), [layers, 1, size]);
    const { decoder_out, h_out, c_out } = await this.decoder.run({
      token: new ort.Tensor("int64", BigInt64Array.of(BigInt(token)), [1, 1]),
      h: before?.h ?? empty(),
      c: before?.c ?? empty(),
    });
    return { decoder_out: decoder_out!, h: h_out!, c: c_out! };
  }

  /** It can't be told which names to expect. */
  protected async hear(
    sound: Int16Array,
    _names: string,
    take: (token: number | undefined) => boolean,
  ): Promise<void> {
    const { blank_token_id: blank, vocab_size: words, durations } = this.shape;
    const { values, frames } = features(sound);
    const { encoder_out: heard } = await this.encoder.run({
      input_features: new ort.Tensor("float32", values, [1, frames, BANDS]),
    });
    const [, steps, width] = heard!.dims as [number, number, number];
    const said = heard!.data as Float32Array<ArrayBuffer>;
    let memory = await this.remember(blank);
    let written = 0;
    let began = performance.now();
    // oxlint-disable no-await-in-loop -- each goes on from the one before
    for (let step = 0; step < steps;) {
      if (performance.now() - began > TURN) {
        await new Promise((go) => setTimeout(go));
        began = performance.now();
      }
      const { logits } = await this.joint.run({
        encoder_frame: new ort.Tensor("float32", said.slice(step * width, (step + 1) * width), [
          1,
          width,
        ]),
        decoder_out: memory.decoder_out,
      });
      const answer = logits!.data as Float32Array;
      const token = largest(answer.subarray(0, words));
      const on = durations[largest(answer.subarray(words))]!;
      if (!take(token === blank ? undefined : token)) return;
      if (token !== blank) {
        memory = await this.remember(token, memory);
        written += 1;
      }
      const stays = on === 0 && token !== blank && written < this.shape.max_symbols_per_step;
      if (stays) continue;
      step += Math.max(1, on);
      written = 0;
    }
    // oxlint-enable no-await-in-loop
  }
}
