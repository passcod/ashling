import type { Classified } from "./pkg/ashling_wasm.js";

/** The type of what goes on the clipboard beside the plain text, for only the editor to read. */
export const CLIPPING = "application/x-ashling";

/** Starts a new line in the same paragraph. */
export const LINE = "\u2028";

/** The same shape for programs that know of paragraphs. */
export function toHtml(text: string): string {
  const escaped = text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
  const paragraphs = escaped.replaceAll(LINE, "<br>").split("\n");
  return paragraphs.map((p) => `<p>${p || "<br>"}</p>`).join("");
}

export interface Clipping {
  text: string;
  /** What of it is classified, with offsets in it. */
  classified: Classified[];
}

export function pack(document: string, clipping: Clipping): string {
  return JSON.stringify({ document, ...clipping });
}

/** Reads what was copied, to put in a document. Returns nothing for what isn't a clipping. */
export function unpack(document: string, packed: string): Clipping | undefined {
  // Any page can put something there.
  let found: { document?: unknown; text?: unknown; classified?: unknown } | null;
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
  return { text: found.text, classified };
}
