import runtime from "onnxruntime-web/ort-wasm-simd-threaded.asyncify.wasm?url&no-inline";
import * as ort from "onnxruntime-web/webgpu";
import { RATE } from "../listening/sound.js";
import { Gemma } from "../tidying/gemma.js";
import { Cohere } from "./cohere.js";
import { type Answered, type Asked, type Model, tidies } from "./models.js";
import { Parakeet } from "./parakeet.js";
import { Qwen } from "./qwen.js";
import { Runner } from "./runner.js";
import { clear, files, own } from "./store.js";

type Job = Extract<Asked, { ask: "transcribe" | "tidy" | "rework" | "sort" }>;
type Loaded = Runner | Gemma;

const page = self as unknown as {
  postMessage(answer: Answered): void;
  addEventListener(type: "message", heard: (event: MessageEvent<Asked>) => void): void;
};

function tell(answer: Answered): void {
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker has none
  page.postMessage(answer);
}

/** Models that are loaded, or being loaded, by name. */
const loaded = new Map<string, Promise<Loaded>>();
const jobs: Job[] = [];
let working: Promise<void> | undefined;
let loading: Promise<unknown> = Promise.resolve();

/** What runs a model that recognises speech. */
function kindOf({ name }: Model) {
  if (name.startsWith("cohere-")) return Cohere;
  return name.startsWith("parakeet-") ? Parakeet : Qwen;
}

function why(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function begin(model: Model, id: number): Promise<Loaded> {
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
  if (tidies(model)) {
    return Gemma.load(kept, (part) => tell({ id, part, parts: Gemma.parts }));
  }
  const Kind = kindOf(model);
  return Kind.load(kept, (part) => tell({ id, part, parts: Kind.parts }));
}

function load(model: Model, id: number): Promise<Loaded> {
  let ready = loaded.get(model.name);
  if (!ready) {
    ready = loading.then(() => begin(model, id));
    loaded.set(model.name, ready);
    loading = ready.catch(() => loaded.delete(model.name));
  }
  return ready;
}

function next(): Job | undefined {
  const at = jobs.findIndex((job) => job.ask !== "transcribe" || !job.preview);
  return jobs.splice(Math.max(0, at), 1)[0];
}

async function change({
  ask,
  id,
  model,
  text,
  names,
}: Extract<Job, { ask: "tidy" | "rework" }>): Promise<void> {
  const loadedModel = await load(model, id);
  if (loadedModel instanceof Runner) throw new Error(`${model.name} can't change a text.`);
  const began = performance.now();
  const expected = names
    .split("\n")
    .map((name) => name.trim())
    .filter(Boolean);
  const through = (done: number) => tell({ id, tidied: done / text.length });
  const changed =
    ask === "tidy"
      ? { text: await loadedModel.tidy(text, expected, through) }
      : await loadedModel.rework(text, expected, through);
  tell({ id, done: { ...changed, took: performance.now() - began, length: 0 } });
}

async function sort({ id, model, sentences, start }: Extract<Job, { ask: "sort" }>): Promise<void> {
  const loadedModel = await load(model, id);
  if (loadedModel instanceof Runner) throw new Error(`${model.name} can't sort sentences.`);
  const began = performance.now();
  const all = sentences.length - start;
  const kinds = await loadedModel.sort(sentences, start, (done) =>
    tell({ id, tidied: done / all }),
  );
  tell({ id, done: { text: "", took: performance.now() - began, length: 0, kinds } });
}

function run(job: Job): Promise<void> {
  if (job.ask === "transcribe") return transcribe(job);
  return job.ask === "sort" ? sort(job) : change(job);
}

async function transcribe(job: Extract<Job, { ask: "transcribe" }>): Promise<void> {
  const { id, model, sound, names, preview } = job;
  const runner = await load(model, id);
  if (!(runner instanceof Runner)) throw new Error(`${model.name} can't recognise speech.`);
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
  const took = performance.now() - began;
  tell({ id, done: text === undefined ? undefined : { text, took, length } });
}

async function work(): Promise<void> {
  for (let job; (job = next());) {
    try {
      // oxlint-disable-next-line no-await-in-loop -- there's only one graphics processor
      await run(job);
    } catch (error) {
      tell({ id: job.id, failed: why(error) });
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
  let done: Promise<unknown>;
  if (data.ask === "load") {
    done = load(data.model, id);
  } else if (data.ask === "keep" || data.ask === "delete") {
    done = keep(data.ask === "keep" ? data.models : []);
  } else {
    jobs.push(data);
    working ??= work();
    return;
  }
  if (data.ask === "delete") done = done.then(clear);
  done.then(
    () => tell({ id, done: undefined }),
    (error: unknown) => tell({ id, failed: why(error) }),
  );
});
