import type { View } from "./pkg/ashling_wasm.js";

const KEY = "ashling-style";

export type Style = Record<string, string>;

interface Setting {
  setting: string;
  name: string;
  /** Each value and what it's called, the first being the default until the author chooses one. */
  values: [string, string][];
}

// spec: FMT#document-style
export const SETTINGS: Setting[] = [
  {
    setting: "paragraphs",
    name: "Paragraphs",
    values: [
      ["gap", "Gap between"],
      ["indent", "Indented first line"],
    ],
  },
  {
    setting: "sceneBreaks",
    name: "Scene breaks",
    values: [
      ["line", "Faint line"],
      ["asterism", "Asterism"],
      ["stars", "Stars"],
      ["space", "Only space"],
    ],
  },
];

type Untold = Record<string, string | null>;

interface Kept {
  style: Style;
  /** What the account has yet to be told, with nothing for what is no longer chosen. */
  untold: Untold;
}

const watching = new Set<() => void>();

function kept(): Kept {
  try {
    const found = JSON.parse(localStorage.getItem(KEY) ?? "") as Partial<Kept>;
    return { style: found.style ?? {}, untold: found.untold ?? {} };
  } catch {
    return { style: {}, untold: {} };
  }
}

function keep(now: Kept): void {
  localStorage.setItem(KEY, JSON.stringify(now));
  for (const tell of watching) tell();
}

addEventListener("storage", ({ key }) => {
  if (key === KEY) for (const tell of watching) tell();
});

/** The author's defaults, where they chose any. */
export function defaults(): Style {
  return kept().style;
}

/** Calls back when the author's defaults change. Returns what stops that. */
export function watchDefaults(tell: () => void): () => void {
  watching.add(tell);
  return () => watching.delete(tell);
}

export function setDefault(setting: string, value: string): void {
  const now = kept();
  keep({
    style: { ...now.style, [setting]: value },
    untold: { ...now.untold, [setting]: value },
  });
}

/** What the account has yet to be told, if anything. */
export function untold(): Untold | undefined {
  const now = kept().untold;
  return Object.keys(now).length > 0 ? now : undefined;
}

/** Takes on the account's defaults, but for what was chosen here since it was `told`. */
export function receive(style: Style, told: Untold = {}): void {
  const now = kept();
  const rest = Object.entries(now.untold).filter(([k, v]) => told[k] !== v);
  const merged = { ...style };
  for (const [setting, value] of rest) {
    if (value === null) delete merged[setting];
    else merged[setting] = value;
  }
  keep({ style: merged, untold: Object.fromEntries(rest) });
}

/** The value of a setting among those the editor knows. */
export function chosen({ setting, values }: Setting, style: Style): string {
  const value = style[setting];
  return values.some(([known]) => known === value) ? value! : values[0]![0];
}

/** The classes that make a document look as it should. */
export function look(style: View["style"], byDefault: Style): string[] {
  const own = Object.fromEntries(style.map((s) => [s.setting, s.value]));
  return SETTINGS.map((s) => `${s.setting}-${chosen(s, { ...byDefault, ...own })}`);
}
