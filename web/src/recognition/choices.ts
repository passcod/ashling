import type { Pace } from "../listening/again.js";
import { type Model, kindOf } from "./models.js";

/** Where the choices are kept in this browser. */
const CHOICES = "ashling-dictation";

/** The services that the server has recordings transcribed and sorted by. */
export const SERVICE = "service";
export const NONE = "none";
/** Whatever is best of what this device can do. */
export const AUTO = "auto";

export const ROLES = ["preview", "text", "tidy", "sort", "rework"] as const;
export type Role = (typeof ROLES)[number];

/** What does each thing: `SERVICE`, `NONE`, or the name of a model to run in the browser. */
export interface Choices extends Pace {
  /** For the preview while speaking. */
  preview: string;
  /** For what goes in the text. */
  text: string;
  /** What tidies that. */
  tidy: string;
  /** What tells notes and instructions from it. */
  sort: string;
  /** Whether the service is told the names to expect. */
  hint: boolean;
  /** What can rework it into what would have been typed. */
  rework: string;
  /** Whether to do that with each recording, once all of it is in the text. */
  always: boolean;
}

/** The same, where each can also be `AUTO`. */
export type Chosen = Choices;

const USUAL: Chosen = {
  preview: AUTO,
  text: AUTO,
  tidy: AUTO,
  sort: AUTO,
  hint: true,
  rework: AUTO,
  always: true,
  every: 2,
  window: 15,
};

/** How much of it all the browser does by itself, from the most to the least. */
export const ALL = 0;
export const SPEECH = 1;
export const LIGHT = 2;
export const SERVICES = 3;

function or(choice: string, auto: string): string {
  return choice === AUTO ? auto : choice;
}

// spec: DIC#what-is-used-by-default
/** Settles what is left to the editor, given the models there are and how much to do with them. */
export function resolve(chosen: Chosen, models: Model[], level: number): Choices {
  const of = (kind: string) => models.find((m) => kindOf(m.name) === kind)?.name;
  const small = level < SERVICES ? of("parakeet") : undefined;
  const large = level < LIGHT ? of("cohere") : undefined;
  const changes = level === ALL ? of("gemma") : undefined;
  const text = or(chosen.text, large ?? small ?? SERVICE);
  return {
    ...chosen,
    preview: or(chosen.preview, small ?? large ?? SERVICE),
    text,
    tidy: or(chosen.tidy, changes ?? NONE),
    sort: or(chosen.sort, changes ?? (text === SERVICE ? SERVICE : NONE)),
    rework: or(chosen.rework, changes ?? NONE),
  };
}

export function recall(): Chosen {
  try {
    const kept = JSON.parse(localStorage.getItem(CHOICES) ?? "{}") as Partial<Chosen>;
    const chosen = { ...USUAL, ...kept };
    for (const role of ROLES) {
      const known = [SERVICE, NONE, AUTO].includes(chosen[role]) || kindOf(chosen[role]);
      if (!known) chosen[role] = AUTO;
    }
    return chosen;
  } catch {
    return USUAL;
  }
}

export function remember(chosen: Chosen): void {
  localStorage.setItem(CHOICES, JSON.stringify(chosen));
}

/** Whether what is said is sent to another company while it's recorded. */
export function sends({ preview, text }: Choices): boolean {
  return preview === SERVICE || text === SERVICE;
}

/** The models that are needed, the one wanted first at the front. */
export function needed(choices: Choices): string[] {
  return [...new Set(ROLES.map((role) => choices[role]))].filter(
    (name) => name !== SERVICE && name !== NONE,
  );
}
