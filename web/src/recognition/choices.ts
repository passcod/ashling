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
}

const USUAL: Choices = { preview: SERVICE, text: SERVICE, tidy: NONE, every: 2, window: 15 };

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
export function needed({ preview, text, tidy }: Choices): string[] {
  return [...new Set([preview, text, tidy])].filter((name) => name !== SERVICE && name !== NONE);
}
