import { models as offered } from "../account.js";
import type { Answered, Asked, Model, Transcribed } from "./models.js";

/** Where the models last offered are kept, for when the server can't be reached. */
const MODELS = "ashling-models";

interface Waiting {
  done: (transcribed: Transcribed | undefined) => void;
  failed: (reason: Error) => void;
  arrived: ((bytes: number) => void) | undefined;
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
    waiting.delete(data.id);
    if ("failed" in data) asker?.failed(new Error(data.failed));
    else asker?.done(data.done);
  });
  begun.addEventListener("error", (event) => {
    // Another one is begun the next time.
    worker = undefined;
    begun.terminate();
    const all = [...waiting.values()];
    waiting.clear();
    for (const { failed } of all) failed(new Error(event.message || "It stopped working."));
  });
  return begun;
}

function ask(
  request: Request,
  arrived?: (bytes: number) => void,
): Promise<Transcribed | undefined> {
  worker ??= begin();
  asked += 1;
  const id = asked;
  const answer = new Promise<Transcribed | undefined>((done, failed) =>
    waiting.set(id, { done, failed, arrived }),
  );
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker has none
  worker.postMessage({ ...request, id });
  return answer;
}

/** Whether this browser can run models, going by what they need of the graphics processor. */
export async function able(): Promise<boolean> {
  interface Adapter {
    features: Set<string>;
  }
  const { gpu } = navigator as { gpu?: { requestAdapter(): Promise<Adapter | null> } };
  const adapter = await gpu?.requestAdapter().catch(() => null);
  return adapter?.features.has("shader-f16") ?? false;
}

/** The models there are to choose from. */
export async function available(): Promise<Model[]> {
  if (!(await able())) return [];
  try {
    const models = await offered();
    localStorage.setItem(MODELS, JSON.stringify(models));
    return models;
  } catch {
    return JSON.parse(localStorage.getItem(MODELS) ?? "[]") as Model[];
  }
}

/** Gets a model ready, downloading it if need be. */
export async function load(model: Model, arrived: (bytes: number) => void): Promise<void> {
  // Otherwise the browser can delete it when it's short of room.
  await navigator.storage.persist();
  await ask({ ask: "load", model }, arrived);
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
  names: string,
  preview: boolean,
): Promise<Transcribed | undefined> {
  return ask({ ask: "transcribe", model, sound, names, preview });
}
