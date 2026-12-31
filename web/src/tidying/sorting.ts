import type { AsideKind } from "../pkg/ashling_wasm.js";

/** How many sentences to ask about at once, and how many to show before and after them. */
const AT_ONCE = 12;
const BEFORE = 6;
const AFTER = 3;

const LETTERS = "ABCDEFG";
/** What a sentence can be, which is told by its letter. */
// spec: DIC#what-isnt-the-text
export const KINDS: [AsideKind | undefined, string][] = [
  [
    undefined,
    "story: Text of the story itself: narration or dialogue, including unfinished or misheard sentences.",
  ],
  [
    "note",
    "note: The author's own thoughts about the story, its world or its wording, not part of the text.",
  ],
  [
    "instruction",
    "instruction: The author says how the text should be written, punctuated or formatted.",
  ],
  [
    "marker",
    "marker: The author says who is speaking, or that they are returning to the story or dialogue.",
  ],
  ["spelling", "spelling: The author spells out a name or word."],
  ["correction", "correction: The author replaces the wording they have just said."],
  ["retake", "retake: The author says a phrase again to get it right, with nothing new."],
];

const RULES = `This is a transcript of an author dictating a story aloud. Besides the story, they say other things to themselves. For each sentence you're asked about, answer with the letter of what it is:

${KINDS.map(([, about], i) => `${LETTERS[i]}: ${about}`).join("\n")}`;

/** An example, with the letter of what each sentence of it is. */
const EXAMPLE: [string, string][] = [
  ["The bridge was closed, and Marguerite had to go round.", "A"],
];

function plain(sentence: string): string {
  return sentence.replaceAll(/<\||\|>|\s+/g, " ");
}

function turn(who: string, says: string): string {
  return `<|turn>${who}\n${says}<turn|>\n`;
}

/** What to ask about a sentence, after which the model writes its letter. */
export function question(i: number, sentence: string): string {
  return `${turn("user", `What is sentence [${i}], “${plain(sentence)}”?`)}<|turn>model\n`;
}

function shown(sentences: [number, string][]): string {
  const all = sentences.map(([i, sentence]) => `[${i}] ${plain(sentence)}`).join("\n");
  return turn("user", all) + turn("model", "Which sentence?");
}

export interface Passage {
  /** What to have the model read before it's asked. */
  prompt: string;
  /** The numbers of the sentences to ask about. */
  asked: number[];
}

/** Splits sentences into passages to ask about. Those before `start` are only shown. */
export function passages(sentences: string[], start: number): Passage[] {
  const example = EXAMPLE.map(([sentence], i): [number, string] => [i, sentence]);
  const answers = EXAMPLE.map(([sentence, kind], i) => `${question(i, sentence)}${kind}<turn|>\n`);
  const rules = `<bos>${turn("system", RULES)}${shown(example)}${answers.join("")}`;
  const found: Passage[] = [];
  for (let first = start; first < sentences.length; first += AT_ONCE) {
    const end = Math.min(sentences.length, first + AT_ONCE);
    const from = Math.max(0, first - BEFORE);
    const around = sentences.slice(from, end + AFTER);
    found.push({
      prompt: rules + shown(around.map((sentence, i): [number, string] => [from + i, sentence])),
      asked: Array.from({ length: end - first }, (_, i) => first + i),
    });
  }
  return found;
}

export { BEFORE, LETTERS };
