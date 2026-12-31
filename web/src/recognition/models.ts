/** A file of a model, by its name and size in bytes. */
export interface ModelFile {
  name: string;
  size: number;
}

/** A model that the server has for recognising speech in the browser. */
export interface Model {
  name: string;
  version: string;
  files: ModelFile[];
}

export function sizeOf(model: Model): number {
  return model.files.reduce((sum, file) => sum + file.size, 0);
}

export interface Transcribed {
  text: string;
  /** How long it took, and how long the sound was, in milliseconds. */
  took: number;
  length: number;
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
  /** Lets go of every model but these. */
  | { ask: "keep"; id: number; models: string[] }
  | { ask: "delete"; id: number };

/** What the worker says to that. */
export type Answered =
  | { id: number; done: Transcribed | undefined }
  | { id: number; failed: string }
  | { id: number; arrived: number };
