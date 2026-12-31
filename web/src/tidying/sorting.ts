import type { AsideKind } from "../pkg/ashling_wasm.js";

declare const process: { env: Record<string, string> };
const BIG_ONE = process.env.WAY === "big";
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

const SMALL = [
  "The bridge was closed, and Marguerite had to go round.",
  "Is that how you spell it?",
  "M A R G U E R I T E.",
  '"You took your time," said Oban.',
  "Oban said. No, Oban shouted.",
  "She didn't answer.",
  "She didn't answer him.",
  "Why would she?",
  "I need to give him more of a reason to be angry.",
  "Close the quotes there.",
  "Right, Marguerite again.",
  '"The bridge is closed."',
  "The what?",
];
/** Some of those, not in order, with the letters of what they are. */
const SMALL_ANSWERS: [number, string][] = [
  [1, "B"],
  [0, "A"],
  [2, "E"],
  [4, "F"],
  [7, "A"],
  [8, "B"],
  [9, "C"],
  [10, "D"],
  [6, "F"],
  [3, "A"],
  [11, "A"],
];

const EXAMPLE = BIG_ONE ? ["The bridge was closed, and Marguerite had to go round.", "Is that how you spell it?", "M A R G U E R I T E.", "\"You took your time,\" said Oban.", "He could have been there for hours.", "That's too harsh, maybe he just shrugs.", "Why would he be angry with her at all?", "I need to work that out before chapter six.", "Right, where was I.", "\"The bridge is closed.\"", "\"The what?\"", "Close the quotes there.", "He shrugged.", "He shrugged and looked away.", "Had he always been like this?", "She thought about the letter in her pocket.", "In her bag, not her pocket.", "I think it was raining in the last scene, so her coat should be wet.", "Marguerite says this.", "\"I had to come round by the mill.\"", "It was four miles at least.", "Is it four miles? It might be more like six.", "New line.", "Nobody spoke.", "Nobody spoke.", "That works.", "Then the kettle began to sing."] : SMALL;
const ANSWERS: [number, string][] = BIG_ONE ? [[0, "A"], [1, "B"], [2, "E"], [3, "A"], [4, "A"], [5, "B"], [6, "B"], [7, "B"], [8, "D"], [9, "A"], [10, "A"], [11, "C"], [12, "A"], [13, "F"], [14, "A"], [15, "A"], [16, "F"], [17, "B"], [18, "D"], [19, "A"], [20, "A"], [21, "B"], [22, "C"], [23, "A"], [24, "G"], [25, "B"], [26, "A"]] : SMALL_ANSWERS;
/**
 * How much likelier a note is right after another, as they come in runs, and how much likelier the
 * story is than it seems.
 */
const RUN = 3;
const STORY = -1;

/** The likeliest kinds of sentences in a row, by the scores of each kind for each of them. */
export function likeliestRun(scores: number[][]): (AsideKind | undefined)[] {
  console.log("RAW " + JSON.stringify(scores));
  let best = KINDS.map((_, kind) => ({ total: 0, path: [kind] }));
  for (const [i, each] of scores.entries()) {
    best = KINDS.map(([name], kind) => {
      const score = each[kind]! + (kind === 0 ? STORY : 0);
      if (i === 0) return { total: score, path: [kind] };
      const totals = best.map(
        ({ total }, last) => total + (name === "note" && last === kind ? RUN : 0),
      );
      const last = totals.indexOf(Math.max(...totals));
      return { total: totals[last]! + score, path: [...best[last]!.path, kind] };
    });
  }
  const { path } = best.reduce((a, b) => (b.total > a.total ? b : a));
  return scores.length > 0 ? path.map((kind) => KINDS[kind]![0]) : [];
}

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
  const example = EXAMPLE.map((sentence, i): [number, string] => [i, sentence]);
  const answers = ANSWERS.map(([i, letter]) => `${question(i, EXAMPLE[i]!)}${letter}<turn|>\n`);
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
