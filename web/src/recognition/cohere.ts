import type { Tokenizer } from "@huggingface/tokenizers";
import type { InferenceSession, Tensor } from "onnxruntime-web/webgpu";
import * as ort from "onnxruntime-web/webgpu";
import { features } from "./cohere-features.js";
import { Runner, json, session, tokenizer } from "./runner.js";
import { BANDS } from "./spectrum.js";
import type { Files } from "./store.js";

/** Asks for punctuated English, with nothing that was said left out. */
const PROMPT = ["<|startofcontext|>", "<|startoftranscript|>", "<|pnc|>", "<|verbatim|>", "<|en|>"];
const END = "<|endoftext|>";

interface Shape {
  decoder_start_token_id: number;
  decoder_config: { head_dim: number; num_hidden_layers: number; num_key_value_heads: number };
}

type Cache = Record<string, Tensor>;

function dispose(cache: Cache): void {
  for (const tensor of Object.values(cache)) tensor.dispose();
}

/** Cohere Transcribe 2: an encoder, and a decoder that looks back at what it made of the sound. */
export class Cohere extends Runner {
  static readonly parts = 2;
  protected readonly most = 35;
  protected readonly look = 10;
  private readonly prompt: number[];
  private readonly end: number;

  private constructor(
    private readonly encoder: InferenceSession,
    private readonly decoder: InferenceSession,
    private readonly shape: Shape,
    tokens: Tokenizer,
  ) {
    super([encoder, decoder], tokens);
    this.prompt = [shape.decoder_start_token_id, ...PROMPT.map((token) => this.known(token))];
    this.end = this.known(END);
  }

  static async load(files: Files, loading: (part: number) => void): Promise<Cohere> {
    const shape = (await json(files, "config.json")) as Shape;
    const layers = Array.from({ length: shape.decoder_config.num_hidden_layers }, (_, i) => i);
    loading(1);
    const encoder = await session(files, "encoder.onnx", {
      weights: "encoder.onnx.data",
      stays: layers.flatMap((i) => [`cross_key.${i}`, `cross_value.${i}`]),
    });
    loading(2);
    const decoder = await session(files, "decoder.onnx", {
      stays: layers.flatMap((i) => [`present_key.${i}`, `present_value.${i}`]),
    });
    return new Cohere(encoder, decoder, shape, await tokenizer(files));
  }

  private known(token: string): number {
    const id = this.tokens.token_to_id(token);
    if (id === undefined) throw new Error(`The model doesn't know ${token}.`);
    return id;
  }

  /** It can't be told which names to expect. */
  protected async hear(
    sound: Int16Array,
    _names: string,
    take: (token: number | undefined) => boolean,
  ): Promise<void> {
    const { values, frames } = features(sound);
    const heard = await this.encoder.run({
      input_features: new ort.Tensor("float32", values, [1, frames, BANDS]),
    });
    let cache: Cache = {};
    const { head_dim: size, num_hidden_layers: layers } = this.shape.decoder_config;
    const heads = this.shape.decoder_config.num_key_value_heads;
    for (let i = 0; i < layers; i += 1) {
      for (const part of ["key", "value"]) {
        const empty = new ort.Tensor("float32", new Float32Array(0), [1, heads, 0, size]);
        cache[`past_${part}.${i}`] = empty;
      }
    }
    let input = this.prompt;
    try {
      while (take(undefined)) {
        // oxlint-disable-next-line no-await-in-loop -- each goes on from the one before
        const { logits, ...present } = await this.decoder.run({
          ...heard,
          ...cache,
          input_ids: new ort.Tensor("int64", BigInt64Array.from(input, BigInt), [1, input.length]),
        });
        dispose(cache);
        cache = Object.fromEntries(
          Object.entries(present).map(([name, tensor]) => [
            name.replace("present", "past"),
            tensor,
          ]),
        );
        const last = (logits!.data as Float32Array).subarray(-logits!.dims[2]!);
        const token = last.reduce((most, value, i) => (value > last[most]! ? i : most), 0);
        if (token === this.end || !take(token)) return;
        input = [token];
      }
    } finally {
      dispose(cache);
      dispose(heard);
    }
  }
}
