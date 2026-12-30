import { LINE, type Clipping } from "./clipboard.js";
import { SCENE_BREAK } from "./format.js";
import type { Styled } from "./pkg/ashling_wasm.js";

type Marks = Record<string, string>;

const ELEMENTS: Record<string, [property: string, value: string]> = {
  B: ["weight", "bold"],
  STRONG: ["weight", "bold"],
  I: ["slant", "italic"],
  EM: ["slant", "italic"],
  U: ["underline", "single"],
  S: ["strike", "single"],
  STRIKE: ["strike", "single"],
  DEL: ["strike", "single"],
};

const HEADINGS: Record<string, string> = { H1: "1", H2: "2", H3: "2", H4: "2", H5: "2", H6: "2" };

const BLOCKS = new Set(
  (
    "ADDRESS ARTICLE ASIDE BLOCKQUOTE DD DIV DL DT FIGCAPTION FIGURE FOOTER H1 H2 H3 H4 H5 H6 " +
    "HEADER LI MAIN NAV OL P PRE SECTION TABLE TR UL"
  ).split(" "),
);

const SKIPPED = new Set(["HEAD", "SCRIPT", "STYLE", "TEMPLATE", "TITLE", "NOSCRIPT"]);

function marksOf(element: HTMLElement, around: Marks): Marks {
  const marks = { ...around };
  const known = Object.hasOwn(ELEMENTS, element.tagName) ? ELEMENTS[element.tagName] : undefined;
  if (known) marks[known[0]] = known[1];
  const {
    fontWeight,
    fontStyle,
    fontVariant,
    fontVariantCaps,
    textDecoration,
    textDecorationLine,
  } = element.style;
  // Google Docs puts everything in an element for bold that says it isn't.
  if (fontWeight) {
    if (fontWeight.startsWith("bold") || Number(fontWeight) >= 600) marks["weight"] = "bold";
    else delete marks["weight"];
  }
  if (/italic|oblique/.test(fontStyle)) marks["slant"] = "italic";
  else if (fontStyle === "normal") delete marks["slant"];
  const line = `${textDecoration} ${textDecorationLine}`;
  if (line.includes("underline")) marks["underline"] = "single";
  if (line.includes("line-through")) marks["strike"] = "single";
  if (/small-caps/.test(`${fontVariant} ${fontVariantCaps}`)) marks["caps"] = "small";
  return marks;
}

interface Paragraph {
  text: string;
  styled: Styled[];
  heading: string | undefined;
}

// spec: EDT#copying-and-pasting
/**
 * Formatted text from another program. Returns nothing if it has no formatting the editor knows, as
 * then the plain text says the same.
 */
export function fromHtml(html: string): Clipping | undefined {
  // Nothing in a document made this way runs or loads.
  const { body } = new DOMParser().parseFromString(html, "text/html");
  const paragraphs: Paragraph[] = [];
  let current: Paragraph | undefined;

  const end = () => {
    if (!current) return;
    // A break or space at the end of a paragraph doesn't show.
    current.text = current.text.replace(/ +$/, "").replace(/\u2028$/, "");
    paragraphs.push(current);
    current = undefined;
  };
  const put = (text: string, marks: Marks, heading: string | undefined) => {
    current ??= { text: "", styled: [], heading };
    const from = current.text.length;
    current.text += text;
    for (const [property, value] of Object.entries(marks)) {
      // Headings are bold in most programs without the author having asked for it.
      if (heading && property === "weight") continue;
      const last = current.styled.findLast((s) => s.property === property);
      if (last?.to === from && last.value === value) last.to = current.text.length;
      else
        current.styled.push({ from, to: current.text.length, paragraph: false, property, value });
    }
  };

  const walk = (node: Node, marks: Marks, kept: boolean, heading: string | undefined) => {
    if (node instanceof Text) {
      let text = node.data.replaceAll("\r\n", "\n").replaceAll("\r", "\n");
      if (kept) text = text.replaceAll("\n", LINE);
      else {
        text = text.replaceAll(/[ \t\n\f]+/g, " ");
        if (!current || /[ \u2028]$/.test(current.text)) text = text.replace(/^ /, "");
      }
      if (text) put(text, marks, heading);
      return;
    }
    if (!(node instanceof HTMLElement) || SKIPPED.has(node.tagName)) return;
    if (node.tagName === "BR") {
      if (!node.classList.contains("Apple-interchange-newline")) put(LINE, {}, heading);
      return;
    }
    if (node.tagName === "HR") {
      end();
      put(SCENE_BREAK, {}, undefined);
      end();
      return;
    }
    const block = BLOCKS.has(node.tagName);
    if (block) end();
    const { whiteSpace } = node.style;
    const keeps = whiteSpace ? whiteSpace.startsWith("pre") : kept || node.tagName === "PRE";
    const inner = marksOf(node, marks);
    for (const child of node.childNodes) {
      walk(child, inner, keeps, HEADINGS[node.tagName] ?? heading);
    }
    if (node.tagName === "TD" && node.nextElementSibling) put("\t", {}, heading);
    if (block) end();
  };
  walk(body, {}, false, undefined);
  end();

  let text = "";
  const styled: Styled[] = [];
  let special = false;
  for (const [n, paragraph] of paragraphs.entries()) {
    if (n > 0) text += "\n";
    const at = text.length;
    text += paragraph.text;
    special ||= paragraph.text === SCENE_BREAK;
    if (paragraph.heading) {
      const heading = { property: "heading", value: paragraph.heading };
      styled.push({ from: at, to: at, paragraph: true, ...heading });
    }
    for (const s of paragraph.styled) {
      const to = Math.min(s.to, paragraph.text.length);
      if (s.from < to) styled.push({ ...s, from: at + s.from, to: at + to });
    }
  }
  if (styled.length === 0 && !special) return undefined;
  return { text, classified: [], styled, styles: [] };
}
