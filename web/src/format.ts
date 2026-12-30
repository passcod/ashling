import { LINE } from "./clipboard.js";
import type { Styled } from "./pkg/ashling_wasm.js";

/** What a value looks like and is called, or is called without it. */
interface Known {
  name: string;
  /** How it's shown to programs that take HTML, when it isn't by an element of its own. */
  css?: string;
  element?: string;
}

// spec: FMT#formatting-of-text
/** The formatting of text the editor knows. Any other is kept and left alone. */
export const TEXT: Record<string, Record<string, Known>> = {
  weight: { bold: { name: "bold", element: "b" } },
  slant: { italic: { name: "italic", element: "i" } },
  underline: { single: { name: "underlined", element: "u" } },
  strike: { single: { name: "struck through", element: "s" } },
  caps: { small: { name: "small capitals", css: "font-variant-caps: small-caps" } },
  font: {
    serif: { name: "serif", css: "font-family: serif" },
    sans: { name: "sans serif", css: "font-family: sans-serif" },
    mono: { name: "monospace", css: "font-family: monospace" },
    hand: { name: "handwritten", css: "font-family: cursive" },
  },
};

// spec: FMT#formatting-of-paragraphs
export const PARAGRAPHS: Record<string, Record<string, Known>> = {
  heading: {
    "1": { name: "chapter heading", element: "h1" },
    "2": { name: "section heading", element: "h2" },
  },
};

function known({ paragraph, property, value }: Styled): Known | undefined {
  const properties = paragraph ? PARAGRAPHS : TEXT;
  // What is in a document could be named anything, such as what every object has.
  if (!Object.hasOwn(properties, property)) return undefined;
  const values = properties[property]!;
  return Object.hasOwn(values, value) ? values[value] : undefined;
}

/** The class that shows it, if it's known. */
export function classOf(styled: Styled): string | undefined {
  return known(styled) && `${styled.property}-${styled.value}`;
}

/** What a layer makes of it. */
export function describeStyled(styled: Styled): string {
  if (styled.value) return known(styled)?.name ?? `${styled.property}: ${styled.value}`;
  const values = Object.values((styled.paragraph ? PARAGRAPHS : TEXT)[styled.property] ?? {});
  return `not ${values.length === 1 ? values[0]!.name : `any ${styled.property}`}`;
}

export const SCENE_BREAK = "\u2042";

/** Values for properties of text, empty where there is none. */
export type Chosen = Record<string, string>;

/** Where the paragraph that holds an offset starts. */
function startOf(text: string, at: number): number {
  return text.lastIndexOf("\n", at - 1) + 1;
}

/** What a property is for a whole selection, or for what would be typed there. */
export function valueOf(
  text: string,
  styled: Styled[],
  { from, to }: { from: number; to: number },
  property: string,
): string {
  let start = from;
  let end = to;
  // spec: FMT#text-put-in
  if (from === to) {
    const starts = from === 0 || text[from - 1] === "\n";
    const after = from < text.length && text[from] !== "\n";
    start = starts && after ? from : from - 1;
    end = start + 1;
  }
  let at = start;
  let value: string | undefined;
  for (const s of styled) {
    if (s.paragraph || s.property !== property || s.to <= at || s.from >= end) continue;
    if (s.from > at || (value !== undefined && value !== s.value)) return "";
    value = s.value;
    at = s.to;
    if (at >= end) return value;
  }
  return "";
}

/** What kind of heading every paragraph of a selection is. */
export function headingOf(
  text: string,
  styled: Styled[],
  { from, to }: { from: number; to: number },
): string {
  const headings = new Map(
    styled.filter((s) => s.paragraph && s.property === "heading").map((s) => [s.from, s.value]),
  );
  const first = startOf(text, from);
  const value = headings.get(first) ?? "";
  for (let at = text.indexOf("\n", from) + 1; at > 0 && at < to; at = text.indexOf("\n", at) + 1) {
    if ((headings.get(at) ?? "") !== value) return "";
  }
  return value;
}

// spec: FMT#scene-breaks
/** What to type at an offset to put a scene break there, and how far on to carry on writing. */
export function sceneBreakAt(text: string, at: number): { text: string; skip: number } {
  const before = at === 0 || text[at - 1] === "\n" ? "" : "\n";
  const ends = text[at] === "\n";
  return { text: before + SCENE_BREAK + (ends ? "" : "\n"), skip: ends ? 1 : 0 };
}

function escaped(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll(LINE, "<br>");
}

// spec: EDT#copying-and-pasting
/** Text for programs that know of paragraphs and formatting. */
export function toHtml(text: string, styled: Styled[]): string {
  const parts = styled.filter((s) => !s.paragraph && known(s));
  let start = 0;
  let html = "";
  for (const paragraph of text.split("\n")) {
    const end = start + paragraph.length;
    const cuts = new Set([start, end]);
    for (const { from, to } of parts) {
      for (const at of [from, to]) if (at > start && at < end) cuts.add(at);
    }
    const places = [...cuts].toSorted((a, b) => a - b);
    let inner = "";
    for (let i = 0; i + 1 < places.length; i += 1) {
      const [from, to] = [places[i]!, places[i + 1]!];
      let piece = escaped(text.slice(from, to));
      for (const part of parts.filter((s) => s.from <= from && s.to >= to)) {
        const { element, css } = known(part)!;
        piece = element
          ? `<${element}>${piece}</${element}>`
          : `<span style="${css}">${piece}</span>`;
      }
      inner += piece;
    }
    const heading = styled.find((s) => s.paragraph && s.from === start && known(s)?.element);
    const tag = (heading && known(heading)!.element) ?? "p";
    html += `<${tag}>${inner || "<br>"}</${tag}>`;
    start = end + 1;
  }
  return html;
}
