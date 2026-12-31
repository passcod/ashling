/** Something that recognises sound as it is made, one passage after another. */
export interface Live {
  /** What it has heard of the passage being spoken. */
  readonly heard: string;
  /** The same, if it can be told from it whether a sentence has ended. */
  readonly punctuated: string | undefined;
  /** Takes more sound, and whether there may be speech in the passage yet. */
  add(samples: Int16Array<ArrayBuffer>, spoken: boolean): void;
  /** Starts on the next passage. */
  next(): void;
  stop(): void;
}

/** Starts recognising sound of some samples a second, calling `changed` when it has heard more. */
export type Preview = (rate: number, changed: () => void) => Live;
