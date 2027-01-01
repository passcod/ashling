import type { AsideKind } from "../pkg/ashling_wasm.js";

/** A file of a model, by its name and size in bytes. */
export interface ModelFile {
  name: string;
  size: number;
}

/** A model that the server has for recognising speech in the browser, or tidying it. */
export interface Model {
  name: string;
  version: string;
  files: ModelFile[];
}

export function sizeOf(model: Model): number {
  return model.files.reduce((sum, file) => sum + file.size, 0);
}

/** Whether a model tidies what was recognised, rather than recognising speech. */
export function tidies({ name }: Model): boolean {
  return name.startsWith("gemma-");
}

/** Whether a model can be told which names to expect. */
export function takesNames(name: string): boolean {
  return !name.startsWith("cohere-") && !name.startsWith("parakeet-");
}

export interface Transcribed {
  text: string;
  /** How long it took, and how long the sound was, in milliseconds. */
  took: number;
  length: number;
  /** How many parts of a text were left as they were, as too much of what was made of them was new. */
  left?: number;
  /** What each sentence is, for sentences that were sorted, or nothing for the text itself. */
  kinds?: (AsideKind | undefined)[];
}

/** How far recognising some sound is. Times are in milliseconds. */
export interface Progress {
  /** What was heard so far. */
  text: string;
  /** How much of the sound is done. */
  through: number;
  length: number;
  took: number;
}

/** What the page asks of the worker. */
export type Asked =
  | { ask: "load"; id: number; model: Model }
  | {
      ask: "transcribe";
      id: number;
      model: Model;
      sound: Int16Array<ArrayBuffer>;
      names: string;
      /** Whether it can be left out when there's something else to do. */
      preview: boolean;
    }
  /** Tidies a text, or reworks it. */
  | { ask: "tidy" | "rework"; id: number; model: Model; text: string; names: string }
  /** Tells what isn't meant for the text. Sentences before `start` are only to go by. */
  | { ask: "sort"; id: number; model: Model; sentences: string[]; start: number }
  /** Lets go of every model but these. */
  | { ask: "keep"; id: number; models: string[] }
  | { ask: "delete"; id: number };

/** What the worker says to that. */
export type Answered =
  | { id: number; done: Transcribed | undefined }
  | { id: number; failed: string }
  | { id: number; arrived: number }
  /** Which part of a model is being loaded, from 1, and of how many. */
  | { id: number; part: number; parts: number }
  | { id: number; progress: Progress }
  /** How much of a text is tidied, reworked or sorted, from 0 to 1. */
  | { id: number; tidied: number };
