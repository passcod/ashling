import type { Classified, NamedStyle, Setting, Styled } from "./pkg/ashling_wasm.js";

/** The type of what goes on the clipboard beside the plain text, for only the editor to read. */
export const CLIPPING = "application/x-ashling";

/** Starts a new line in the same paragraph. */
export const LINE = "\u2028";

export interface Clipping {
  text: string;
  /** What of it is classified, with offsets in it. */
  classified: Classified[];
  styled: Styled[];
  /** The named styles it could be formatted with. */
  styles: NamedStyle[];
}

export function pack(document: string, clipping: Clipping): string {
  return JSON.stringify({ document, ...clipping });
}

/** Reads what was copied, to put in a document. Returns nothing for what isn't a clipping. */
export function unpack(document: string, packed: string): Clipping | undefined {
  // Any page can put something there.
  let found: ({ document?: unknown } & { [part in keyof Clipping]?: unknown }) | null;
  try {
    found = JSON.parse(packed);
  } catch {
    return undefined;
  }
  if (typeof found?.text !== "string" || !Array.isArray(found.classified)) return undefined;
  const here = found.document === document;
  const classified: Classified[] = [];
  for (const one of found.classified as (Partial<Classified> | null)[]) {
    const { layer, label, from, to } = one ?? {};
    if (typeof label !== "string" || !Number.isSafeInteger(from) || !Number.isSafeInteger(to)) {
      return undefined;
    }
    if (from! < 0 || to! < 0) return undefined;
    // Layers are numbered in each document apart.
    const known = here && Number.isSafeInteger(layer) ? layer : undefined;
    classified.push({ layer: known, label, from: from!, to: to! });
  }
  const styled: Styled[] = [];
  // What was copied before there was formatting has none.
  for (const one of (Array.isArray(found.styled)
    ? found.styled
    : []) as (Partial<Styled> | null)[]) {
    const { from, to, paragraph, property, value } = one ?? {};
    if (typeof property !== "string" || typeof value !== "string") return undefined;
    if (!Number.isSafeInteger(from) || !Number.isSafeInteger(to)) return undefined;
    if (from! < 0 || to! < from!) return undefined;
    styled.push({ from: from!, to: to!, paragraph: paragraph === true, property, value });
  }
  const styles: NamedStyle[] = [];
  for (const one of (Array.isArray(found.styles)
    ? found.styles
    : []) as (Partial<NamedStyle> | null)[]) {
    const { style, name, look } = one ?? {};
    if (!Number.isSafeInteger(style) || style! < 0) return undefined;
    if (typeof name !== "string" || !name.trim() || !Array.isArray(look)) return undefined;
    const settings = (look as (Partial<Setting> | null)[]).flatMap((s) =>
      typeof s?.setting === "string" && typeof s.value === "string"
        ? [{ setting: s.setting, value: s.value }]
        : [],
    );
    styles.push({ style: style!, name, look: settings });
  }
  return { text: found.text, classified, styled, styles };
}
