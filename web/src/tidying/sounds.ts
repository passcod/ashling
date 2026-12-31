/** The most of a name that can be off for a word to be a mishearing of it. */
const OFF = 0.62;
/** The same for words in small letters, which weren't heard as a name. */
const OFF_SMALL = 0.34;
/** How many words a name can be heard as, besides as many as it has. */
const MORE = 1;

/** Short words that sound like the names of too many people. */
const COMMON = new Set(
  (
    "a all am an and any are as at be been but by came can did do for from go going gone got had " +
    "has have he her here hers him his how i if in into is it its just last late later leave led " +
    "left less let life like line little live long look lot made main make man many me mean men " +
    "mine more most much my near never new no none nor not now of off oh on one only or our out " +
    "over own ran read real really right road room run said same saw say see she so some still " +
    "such take tell than that the their them then there these they thing this those time to too " +
    "took two up us very was we well went were what when where which while who why will with you " +
    "your"
  ).split(" "),
);

/** Spellings that sound alike, which come first the longest. */
const ALIKE: [RegExp, string][] = [
  [/['’.\s-]/gu, ""],
  [/^wh|ph/gu, "f"],
  [/^kn/gu, "n"],
  [/ck|[cq]/gu, "k"],
  [/z/gu, "s"],
  [/ee|ea|ie|y/gu, "i"],
  [/oo|ou/gu, "u"],
  [/(.)\1+/gu, "$1"],
];

function sound(words: string): string {
  let said = words.normalize("NFD").replaceAll(/\p{M}/gu, "").toLowerCase();
  for (const [from, to] of ALIKE) said = said.replaceAll(from, to);
  return said;
}

/** How many letters have to be added, left out or changed to get from one to the other. */
function apart(one: string, other: string): number {
  let row = Array.from({ length: other.length + 1 }, (_, i) => i);
  for (let i = 1; i <= one.length; i += 1) {
    const next = [i];
    for (let j = 1; j <= other.length; j += 1) {
      const same = one[i - 1] === other[j - 1] ? 0 : 1;
      next.push(Math.min(next[j - 1]! + 1, row[j]! + 1, row[j - 1]! + same));
    }
    row = next;
  }
  return row[other.length]!;
}

/** Whether words could be what a name was heard as. */
export function near(words: string, name: string): boolean {
  const [heard, expected] = [sound(words), sound(name)];
  if (!heard || !expected) return false;
  const vowel = /^[aeiou]/u;
  const begins =
    heard[0] === expected[0] || (vowel.test(heard) && vowel.test(expected) && heard.length > 2);
  const off = /\p{Lu}/u.test(words) ? OFF : OFF_SMALL;
  return begins && apart(heard, expected) / Math.max(heard.length, expected.length) <= off;
}

function distance(words: string, name: string): number {
  return apart(sound(words), sound(name));
}

/** Whether words sound more like a name together than without the first or the last of them. */
function together(words: string[], name: string): boolean {
  if (words.length === 1) return true;
  const off = (some: string[]) => distance(some.join(" "), name);
  const all = off(words);
  return all < off(words.slice(1)) && all < off(words.slice(0, -1));
}

export interface Mishearing {
  /** The words that may be a name, by character. */
  from: number;
  to: number;
  name: string;
}

/** Where in a text a name may have been heard as something else. */
export function mishearings(text: string, names: string[]): Mishearing[] {
  const words = [...text.matchAll(/[\p{L}\p{M}]+(?:['’-][\p{L}\p{M}]+)*/gu)].map((word) => {
    const own = /['’]s$/u.exec(word[0])?.[0].length ?? 0;
    return { from: word.index, to: word.index + word[0].length, own };
  });
  const found: Mishearing[] = [];
  for (const name of names) {
    const most = name.split(/\s+/u).length + MORE;
    for (const [i, first] of words.entries()) {
      // Heard as it is.
      if (
        text.startsWith(name, first.from) &&
        !/^[\p{L}\p{M}]/u.test(text.slice(first.from + name.length))
      ) {
        continue;
      }
      let closest: { heard: Mishearing; off: number } | undefined;
      for (let count = 1; count <= most && i + count <= words.length; count += 1) {
        const last = words[i + count - 1]!;
        const between = text.slice(first.from, last.to);
        // A name isn't heard over the end of a sentence.
        if (/[.,;:?!"“”\n]/u.test(between)) break;
        for (const to of new Set([last.to, last.to - last.own])) {
          const heard = text.slice(first.from, to);
          const each = heard.split(/\s+/u);
          // Spelt out, or only everyday words.
          if (each.some((word) => /^\p{Lu}$/u.test(word) && word !== "I")) continue;
          if (each.every((word) => COMMON.has(word))) continue;
          if (!near(heard, name) || !together(each, name)) continue;
          const off = distance(heard, name);
          if (!closest || off < closest.off) {
            closest = { heard: { from: first.from, to, name }, off };
          }
        }
      }
      if (closest) found.push(closest.heard);
    }
  }
  return found;
}
