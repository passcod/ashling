import runtime from "onnxruntime-web/ort-wasm-simd-threaded.asyncify.wasm?url&no-inline";
import * as ort from "onnxruntime-web/webgpu";
import { RATE } from "../listening/sound.js";
import type { Answered, Asked, Model } from "./models.js";
import { Cohere } from "./cohere.js";
import { Qwen } from "./qwen.js";
import type { Runner } from "./runner.js";
import { clear, files, own } from "./store.js";

type Job = Extract<Asked, { ask: "transcribe" }>;

const page = self as unknown as {
  postMessage(answer: Answered): void;
  addEventListener(type: "message", heard: (event: MessageEvent<Asked>) => void): void;
};

function tell(answer: Answered): void {
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker has none
  page.postMessage(answer);
}

/** Models that are loaded, or being loaded, by name. */
const loaded = new Map<string, Promise<Runner>>();
const jobs: Job[] = [];
let working: Promise<void> | undefined;
let loading: Promise<unknown> = Promise.resolve();

function why(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function start(model: Model, id: number): Promise<Runner> {
  const base = new URL("../../api/", self.location.href).href;
  let told = 0;
  const kept = await files(model, base, (arrived) => {
    if (Date.now() - told < 200) return;
    told = Date.now();
    tell({ id, arrived });
  });
  if (!ort.env.wasm.wasmBinary) {
    // Threads need the page to be cut off from others, and the graphics processor does the work.
    ort.env.wasm.numThreads = 1;
    ort.env.wasm.wasmBinary = await own(new URL(runtime, self.location.href).href);
  }
  const Kind = model.name.startsWith("cohere-") ? Cohere : Qwen;
  return Kind.load(kept, (part) => tell({ id, part, parts: Kind.parts }));
}

function load(model: Model, id: number): Promise<Runner> {
  let ready = loaded.get(model.name);
  if (!ready) {
    ready = loading.then(() => start(model, id));
    loaded.set(model.name, ready);
    loading = ready.catch(() => loaded.delete(model.name));
  }
  return ready;
}

function next(): Job | undefined {
  const at = jobs.findIndex((job) => !job.preview);
  return jobs.splice(Math.max(0, at), 1)[0];
}

async function work(): Promise<void> {
  for (let job; (job = next());) {
    const { id, model, sound, names, preview } = job;
    try {
      // oxlint-disable no-await-in-loop -- there's only one graphics processor
      const runner = await load(model, id);
      const began = performance.now();
      const length = (sound.length / RATE) * 1000;
      const text = await runner.transcribe(
        sound,
        names,
        () => !preview || jobs.length === 0,
        (heard, samples) => {
          if (preview) return;
          const through = (samples / RATE) * 1000;
          const took = performance.now() - began;
          tell({ id, progress: { text: heard, through, length, took } });
        },
      );
      // oxlint-enable no-await-in-loop
      const took = performance.now() - began;
      tell({ id, done: text === undefined ? undefined : { text, took, length } });
    } catch (error) {
      tell({ id, failed: why(error) });
    }
  }
  working = undefined;
}

async function keep(models: string[]): Promise<void> {
  // What is left to do may be for one of the others.
  await working;
  const others = [...loaded].filter(([name]) => !models.includes(name));
  for (const [name] of others) loaded.delete(name);
  await Promise.all(others.map(async ([, model]) => (await model).release()));
}

page.addEventListener("message", ({ data }) => {
  const { id } = data;
  if (data.ask === "transcribe") {
    jobs.push(data);
    working ??= work();
    return;
  }
  let done: Promise<unknown>;
  if (data.ask === "load") done = load(data.model, id);
  else done = keep(data.ask === "keep" ? data.models : []);
  if (data.ask === "delete") done = done.then(clear);
  done.then(
    () => tell({ id, done: undefined }),
    (error: unknown) => tell({ id, failed: why(error) }),
  );
});
