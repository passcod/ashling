import { models as offered } from "../account.js";
import {
  type Answered,
  type Asked,
  type Model,
  type Progress,
  type Transcribed,
  kindOf,
} from "./models.js";
import { NO_ROOM, prune } from "./store.js";

/** Where the models last offered are kept, for when the server can't be reached. */
const MODELS = "ashling-models";

/** What is told of a request before it's done. */
interface Meanwhile {
  arrived?: (bytes: number) => void;
  loading?: (part: number, parts: number) => void;
  progress?: (progress: Progress) => void;
  tidied?: (share: number) => void;
}

interface Waiting extends Meanwhile {
  done: (transcribed: Transcribed | undefined) => void;
  failed: (reason: Error) => void;
}

type Request = Asked extends infer Each ? (Each extends Asked ? Omit<Each, "id"> : never) : never;

let worker: Worker | undefined;
let asked = 0;
const waiting = new Map<number, Waiting>();

function begin(): Worker {
  const begun = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
  begun.addEventListener("message", ({ data }: MessageEvent<Answered>) => {
    const asker = waiting.get(data.id);
    if ("arrived" in data) {
      asker?.arrived?.(data.arrived);
      return;
    }
    if ("part" in data) {
      asker?.loading?.(data.part, data.parts);
      return;
    }
    if ("progress" in data) {
      asker?.progress?.(data.progress);
      return;
    }
    if ("tidied" in data) {
      asker?.tidied?.(data.tidied);
      return;
    }
    waiting.delete(data.id);
    if ("failed" in data) asker?.failed(new Error(data.failed));
    else asker?.done(data.done);
  });
  begun.addEventListener("error", (event) => restart(event.message || "It stopped working."));
  return begun;
}

/** Ends whatever goes on, and has another worker begun the next time. */
export function restart(reason = "It was stopped for something else that failed."): void {
  worker?.terminate();
  worker = undefined;
  const all = [...waiting.values()];
  waiting.clear();
  for (const { failed } of all) failed(new Error(reason));
}

/** Whether something went wrong for want of room to keep it in. */
export function noRoom(error: unknown): boolean {
  return error instanceof Error && error.message === NO_ROOM;
}

function ask(request: Request, meanwhile: Meanwhile = {}): Promise<Transcribed | undefined> {
  worker ??= begin();
  asked += 1;
  const id = asked;
  const answer = new Promise<Transcribed | undefined>((done, failed) =>
    waiting.set(id, { ...meanwhile, done, failed }),
  );
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker has none
  worker.postMessage({ ...request, id });
  return answer;
}

/** Whether this browser can run models, going by what they need of the graphics processor. */
export async function able(): Promise<boolean> {
  interface Adapter {
    features: Set<string>;
    info?: { isFallbackAdapter?: boolean };
  }
  const { gpu } = navigator as { gpu?: { requestAdapter(): Promise<Adapter | null> } };
  const adapter = await gpu?.requestAdapter().catch(() => null);
  // Without a graphics processor, a browser may pretend to have one, which takes forever.
  if (!adapter || adapter.info?.isFallbackAdapter) return false;
  return adapter.features.has("shader-f16");
}

/** The models there are to choose from. */
export async function available(): Promise<Model[]> {
  if (!(await able())) return [];
  try {
    const models = (await offered()).filter((m) => kindOf(m.name));
    localStorage.setItem(MODELS, JSON.stringify(models));
    if (models.length > 0) await prune(models).catch(() => {});
    return models;
  } catch {
    const kept = JSON.parse(localStorage.getItem(MODELS) ?? "[]") as Model[];
    return kept.filter((m) => kindOf(m.name));
  }
}

/** Gets a model ready, downloading it if need be. */
export async function load(
  model: Model,
  arrived: (bytes: number) => void,
  loading: (part: number, parts: number) => void,
): Promise<void> {
  // Otherwise the browser can delete it when it's short of room.
  await navigator.storage.persist();
  await ask({ ask: "load", model }, { arrived, loading });
}

/** Lets go of the memory that other models take. */
export async function keep(models: string[]): Promise<void> {
  if (worker) await ask({ ask: "keep", models });
}

/** Deletes every downloaded model. */
export async function clear(): Promise<void> {
  await ask({ ask: "delete" });
}

/** Recognises sound at 16 kHz, or returns nothing for a preview that something else came before. */
export function transcribe(
  model: Model,
  sound: Int16Array<ArrayBuffer>,
  preview: boolean,
  progress: (progress: Progress) => void,
): Promise<Transcribed | undefined> {
  return ask({ ask: "transcribe", model, sound, preview }, { progress });
}

/** Tidies what was recognised, or reworks it. `tidied` is told how much of it is, from 0 to 1. */
export async function change(
  how: "tidy" | "rework",
  model: Model,
  text: string,
  names: string,
  tidied: (share: number) => void,
): Promise<Transcribed> {
  const done = await ask({ ask: how, model, text, names }, { tidied });
  if (!done) throw new Error(`${model.name} gave nothing.`);
  return done;
}

/**
 * Tells what each sentence from `start` on is. `sorted` is told how many of them are done, from 0
 * to 1.
 */
export async function sort(
  model: Model,
  sentences: string[],
  start: number,
  sorted: (share: number) => void,
): Promise<Transcribed> {
  const done = await ask({ ask: "sort", model, sentences, start }, { tidied: sorted });
  if (!done?.kinds) throw new Error(`${model.name} gave nothing.`);
  return done;
}
