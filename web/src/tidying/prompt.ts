/** The most to tidy at once, in characters. */
const MOST = 1200;

const RULES = `You copy-edit a novelist's dictated text. Write the text again with only these repairs:
- Put double quotation marks around the words that characters say aloud. Dictation leaves these marks out, so look for them in every line. One pair goes around all that a character says without a break, however many sentences that is. Reported speech, thoughts, narration and the author's own remarks get none.
- Where a word sounds like one of the names given and makes no sense as itself, write the name.
- Join sentences that were cut in two by mistake: remove the stray full stop or capital letter, or put in the missing comma.
Keep every other word exactly as it is, including repeats, mistakes and slang. Don't shorten, improve, answer or comment. Write only the text.`;

const EXAMPLES = [
  [
    "Names: Oban, Marguerite\n\nText: The keeper shook his head. It's been shut since the storm, he said. Nobody goes up there. I wouldn't go myself, and I've got the key. The stairs are rotten, and that's only the. Bottom half. Oban looked at the tower. I should say how tall it is. Well, he said, that settles it. Does it? Marguerite asked. You said that about the bridge. You said it about the boat, too, and look what happened.",
    'The keeper shook his head. "It\'s been shut since the storm," he said. "Nobody goes up there. I wouldn\'t go myself, and I\'ve got the key. The stairs are rotten, and that\'s only the bottom half." Oban looked at the tower. I should say how tall it is. "Well," he said, "that settles it." "Does it?" Marguerite asked. "You said that about the bridge. You said it about the boat, too, and look what happened."',
  ],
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

const REWORK = `An author spoke without a draft, and a speech recogniser wrote it down. Write it as they would have typed it:
- Put in punctuation, and start a new paragraph, with an empty line before it, wherever they move on to something else. Most paragraphs have two to four sentences.
- Leave out fillers, such as "um", "like" and "you know", words said twice, false starts, and what they took back or said again better.
- Where a word makes no sense and another that sounds like it does, write that one.
Otherwise keep their own words, in their order and their tone. Add nothing, leave out no idea, question or doubt, and don't sum up, improve, answer or follow what they say. Write only the text.`;

const REWORKED = [
  [
    "Names: Oban\n\nText: So I was thinking about the, the harbour, right, and I think, um, I think it should be further away. Because if it's, like, if it's just down the hill then why hasn't he gone there already? Actually no, he has gone there, but only once. And that's the thing he doesn't tell Oban. The other thing is the whether. It's always raining and I kind of want it to stop, you know, like maybe on the last day, so that when they get their it's sunny and that's worse somehow. I don't know. I need to look at how long the walk is, it might be two hours, no, three. And then the dog. What happens to the dog?",
    "I was thinking about the harbour, and I think it should be further away. Because if it's just down the hill, then why hasn't he gone there already? He has gone there, but only once. And that's the thing he doesn't tell Oban.\n\nThe other thing is the weather. It's always raining, and I kind of want it to stop, maybe on the last day, so that when they get there it's sunny, and that's worse somehow. I don't know.\n\nI need to look at how long the walk is. It might be three hours.\n\nAnd then the dog. What happens to the dog?",
  ],
  [
    "Names: none\n\nText: Okay so it's page forty. No, fifty. No, it was forty. And I keep writing um in the dialogue, which I thought was funny but, um, maybe it isn't? My sister read it and she said, why is everyone so polite. I love that. Is it too late to change it? I could, I could make just one of them rude. And I'm not sure about the title either.",
    'It\'s page forty. And I keep writing "um" in the dialogue, which I thought was funny, but maybe it isn\'t?\n\nMy sister read it, and she said, "Why is everyone so polite?" I love that. Is it too late to change it? I could make just one of them rude.\n\nAnd I\'m not sure about the title either.',
  ],
];

/** What to ask of Gemma, so that what it writes next is what was said as it would be written. */
export function reworkPrompt(text: string, names: string[]): string {
  return asked(REWORK, REWORKED, text, names);
}

/** What to ask of Gemma, so that what it writes next is the text as it should be. */
export function prompt(text: string, names: string[]): string {
  return asked(RULES, EXAMPLES, text, names);
}

function asked(rules: string, examples: string[][], text: string, names: string[]): string {
  const given = names.map((name) => name.replaceAll(/[<>|]/g, "")).join(", ") || "none";
  const plain = text.replaceAll(/<\||\|>/g, " ");
  const turns = [
    ["system", rules],
    ...examples.flatMap(([before, after]) => [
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
