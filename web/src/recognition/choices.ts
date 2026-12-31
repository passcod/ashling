import type { Pace } from "../listening/again.js";

/** Where the choices are kept in this browser. */
const CHOICES = "ashling-recognition";

/** The service that the server has recordings transcribed by. */
export const SERVICE = "service";
export const NONE = "none";

/** What recognises speech: `SERVICE`, or the name of a model to run in the browser. */
export interface Choices extends Pace {
  /** For the preview while speaking. Can also be `NONE`. */
  preview: string;
  /** For what goes in the text. */
  text: string;
  /** What tidies that: the name of a model, or `NONE`. */
  tidy: string;
  /** What tells notes and instructions from it: `SERVICE`, the name of a model, or `NONE`. */
  sort: string;
  /** Whether what recognises speech is told the names to expect, where it can be. */
  hint: boolean;
  /** What can rework it into what would have been typed: the name of a model, or `NONE`. */
  rework: string;
  /** Whether to do that with each recording, once all of it is in the text. */
  always: boolean;
}

const USUAL: Choices = {
  preview: SERVICE,
  text: SERVICE,
  tidy: NONE,
  sort: SERVICE,
  hint: true,
  rework: NONE,
  always: false,
  every: 2,
  window: 15,
};

export function recall(): Choices {
  try {
    return { ...USUAL, ...(JSON.parse(localStorage.getItem(CHOICES) ?? "{}") as object) };
  } catch {
    return USUAL;
  }
}

export function remember(choices: Choices): void {
  localStorage.setItem(CHOICES, JSON.stringify(choices));
}

/** Whether what is said is sent to another company while it's recorded. */
export function sends({ preview, text }: Choices): boolean {
  return preview === SERVICE || text === SERVICE;
}

/** The models that are needed. */
export function needed({ preview, text, tidy, sort, rework }: Choices): string[] {
  return [...new Set([preview, text, tidy, sort, rework])].filter(
    (name) => name !== SERVICE && name !== NONE,
  );
}
