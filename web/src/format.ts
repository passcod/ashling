import { LINE } from "./clipboard.js";
import type { NamedStyle, Setting, Styled, View } from "./pkg/ashling_wasm.js";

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

/** The property that gives text a named style, by its number. */
export const STYLE = "style";
/** The value for ordinary text, whatever a named style says. */
const NONE = "none";

function known(
  kinds: Record<string, Record<string, Known>>,
  { setting, value }: Setting,
): Known | undefined {
  // What is in a document could be named anything, such as what every object has.
  if (!Object.hasOwn(kinds, setting)) return undefined;
  const values = kinds[setting]!;
  return Object.hasOwn(values, value) ? values[value] : undefined;
}

/** The classes that show a look, but for what isn't known of it. */
export function classesOf(look: Setting[]): string {
  return look
    .filter((s) => known(TEXT, s))
    .map((s) => `${s.setting}-${s.value}`)
    .join(" ");
}

/** The class that shows a paragraph's formatting, if it's known. */
export function paragraphClass({ property, value }: Styled): string | undefined {
  return known(PARAGRAPHS, { setting: property, value }) && `${property}-${value}`;
}

/** What a layer makes of it. */
export function describeStyled(
  { paragraph, property, value }: Styled,
  styles: NamedStyle[],
): string {
  if (property === STYLE) {
    const named = styles.find((n) => String(n.style) === value);
    return named ? `in the style “${named.name}”` : "in no style";
  }
  const kinds = paragraph ? PARAGRAPHS : TEXT;
  if (value && value !== NONE) {
    return known(kinds, { setting: property, value })?.name ?? `${property}: ${value}`;
  }
  const values = Object.hasOwn(kinds, property) ? Object.values(kinds[property]!) : [];
  return `not ${values.length === 1 ? values[0]!.name : `any ${property}`}`;
}

export const SCENE_BREAK = "\u2042";

/** Values for properties of text, empty where there is none. */
export type Chosen = Record<string, string>;

/** Where the paragraph that holds an offset starts. */
function startOf(text: string, at: number): number {
  return text.lastIndexOf("\n", at - 1) + 1;
}

interface Selection {
  from: number;
  to: number;
}

/** The characters a selection is of, or that what is typed at a cursor is formatted like. */
function characters(text: string, { from, to }: Selection): Selection {
  if (from !== to) return { from, to };
  // spec: FMT#text-put-in
  const starts = from === 0 || text[from - 1] === "\n";
  const after = from < text.length && text[from] !== "\n";
  const at = starts && after ? from : from - 1;
  return { from: at, to: at + 1 };
}

function valueIn(look: Setting[] | undefined, property: string): string {
  return look?.find((s) => s.setting === property)?.value ?? "";
}

function numbered(view: View, style: string | undefined): NamedStyle | undefined {
  return view.styles.find((n) => String(n.style) === style);
}

/** What a property is for all of a selection or for what is typed next, whatever makes it so. */
export function valueOf(
  view: View,
  selection: Selection,
  chosen: Chosen,
  property: string,
): string {
  const choice = chosen[property];
  if (choice !== undefined) return choice === NONE ? "" : choice;
  const { from, to } = characters(view.text, selection);
  let at = from;
  let value: string | undefined;
  for (const d of view.dressed) {
    if (d.to <= at) continue;
    if (d.from > at) break;
    const here = property === STYLE ? String(d.style ?? "") : valueIn(d.look, property);
    if (value !== undefined && value !== here) return "";
    value = here;
    at = d.to;
    if (at >= to) break;
  }
  const all = at >= to ? (value ?? "") : "";
  return all || valueIn(numbered(view, chosen[STYLE])?.look, property);
}

// spec: FMT#named-styles
/** What to make a property for ordinary text, given what named styles make of it there. */
export function ordinary(
  view: View,
  selection: Selection,
  chosen: Chosen,
  property: string,
): string {
  if (property === STYLE) return "";
  const { from, to } = characters(view.text, selection);
  const there = view.dressed.filter((d) => d.from < to && d.to > from).map((d) => d.style);
  const styles = chosen[STYLE] === undefined ? there : [numbered(view, chosen[STYLE])?.style];
  const says = view.styles.some((n) => styles.includes(n.style) && valueIn(n.look, property));
  return says ? NONE : "";
}

/** How all of a selection looks. */
export function lookOf(view: View, selection: Selection, chosen: Chosen): Setting[] {
  return Object.keys(TEXT)
    .map((setting) => ({ setting, value: valueOf(view, selection, chosen, setting) }))
    .filter((s) => s.value);
}

/** What kind of heading every paragraph of a selection is. */
export function headingOf({ text, styled }: View, { from, to }: Selection): string {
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
/** Part of the text for programs that know of paragraphs and formatting. */
export function toHtml({ text, styled, dressed }: View, from: number, to: number): string {
  let start = from;
  let html = "";
  let next = 0;
  for (const paragraph of text.slice(from, to).split("\n")) {
    const end = start + paragraph.length;
    let inner = "";
    let at = start;
    while (at < end) {
      while (next < dressed.length && dressed[next]!.to <= at) next += 1;
      const here = dressed[next];
      const looks = here !== undefined && here.from <= at ? here : undefined;
      const until = Math.min(end, (looks ? looks.to : here?.from) ?? end);
      let piece = escaped(text.slice(at, until));
      for (const setting of looks?.look ?? []) {
        const { element, css } = known(TEXT, setting) ?? {};
        if (element) piece = `<${element}>${piece}</${element}>`;
        else if (css) piece = `<span style="${css}">${piece}</span>`;
      }
      inner += piece;
      at = until;
    }
    const heading = styled.find((s) => s.paragraph && s.from === start && paragraphClass(s));
    const tag = heading
      ? known(PARAGRAPHS, { setting: heading.property, value: heading.value })!.element!
      : "p";
    html += `<${tag}>${inner || "<br>"}</${tag}>`;
    start = end + 1;
  }
  return html;
}
