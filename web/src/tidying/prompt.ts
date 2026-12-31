/** The most to tidy at once, in characters. */
const MOST = 1200;

const RULES = `You copy-edit a novelist's dictated text. Write the text again with only these repairs:
- Put double quotation marks around the words that characters say aloud. Dictation leaves these marks out, so look for them in every line. Reported speech, thoughts, narration and the author's own remarks get none.
- Where a word sounds like one of the names given and makes no sense as itself, write the name.
- Join sentences that were cut in two by mistake: remove the stray full stop or capital letter, or put in the missing comma.
Keep every other word exactly as it is, including repeats, mistakes and slang. Don't shorten, improve, answer or comment. Write only the text.`;

const EXAMPLES = [
  [
    "Names: Oban, Marguerite\n\nText: Oban wasn't sure what she meant. The boat's gone, she said again. It was. He had seen that from the window. When did you notice? She looked at him as if he had. Asked something else. This morning, she said, before you were up. He wondered what he should have said. Do you want it back? I want to know who took it.",
    'Oban wasn\'t sure what she meant. "The boat\'s gone," she said again. It was. He had seen that from the window. "When did you notice?" She looked at him as if he had asked something else. "This morning," she said, "before you were up." He wondered what he should have said. "Do you want it back?" "I want to know who took it."',
  ],
  [
    "Names: Marguerite, Oban\n\nText: Margaret closed the. Door behind her. Is anyone home? she called. She wondered if she should say she was sorry. Nobody's here but me, said Open. She said that was fine.",
    'Marguerite closed the door behind her. "Is anyone home?" she called. She wondered if she should say she was sorry. "Nobody\'s here but me," said Oban. She said that was fine.',
  ],
  [
    "Names: Marguerite, Oban\n\nText: Did you bring the ladder? No, Oban said, it's still in the barn. Is it? You know it is. Um, this bit needs work. I'm not sure he'd say that. He sat down on the step. We could go and get it.",
    '"Did you bring the ladder?" "No," Oban said, "it\'s still in the barn." "Is it?" "You know it is." Um, this bit needs work. I\'m not sure he\'d say that. He sat down on the step. "We could go and get it."',
  ],
];

/** What to ask of Gemma, so that what it writes next is the text as it should be. */
export function prompt(text: string, names: string[]): string {
  const given = names.map((name) => name.replaceAll(/[<>|]/g, "")).join(", ") || "none";
  const plain = text.replaceAll(/<\||\|>/g, " ");
  const turns = [
    ["system", RULES],
    ...EXAMPLES.flatMap(([before, after]) => [
      ["user", before!],
      ["model", after!],
    ]),
    ["user", `Names: ${given}\n\nText: ${plain}`],
  ];
  const all = turns.map(([who, says]) => `<|turn>${who}\n${says}<turn|>\n`);
  return `<bos>${all.join("")}<|turn>model\n`;
}

/** Splits a text into parts to tidy one at a time, at the ends of sentences where it can. */
export function sections(text: string): string[] {
  const parts: string[] = [];
  let left = text;
  while (left.length > MOST) {
    const near = left.slice(0, MOST);
    const line = near.lastIndexOf("\n") + 1;
    const sentence = [...near.matchAll(/[.?!]["”]?\s+/gu)].at(-1);
    const word = near.search(/\s\S*$/u) + 1;
    const cut = line || (sentence ? sentence.index + sentence[0].length : word) || MOST;
    parts.push(left.slice(0, cut));
    left = left.slice(cut);
  }
  return left ? [...parts, left] : parts;
}
