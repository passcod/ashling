/** The most of the words that can be new, and the least that has to be left. */
const NEW = 0.12;
const LEFT = 0.4;
/** Shorter words are only what holds the others together. */
const SHORT = 3;

function words(text: string): string[] {
  const plain = text.toLowerCase().replaceAll("’", "'");
  return plain.match(/[\p{L}\p{M}\p{N}]+(?:'[\p{L}\p{M}]+)*/gu) ?? [];
}

// spec: DIC#reworking-with-a-model
/** Whether what a model made of something that was said is still what its author said. */
export function faithful(said: string, reworked: string): boolean {
  const before = words(said);
  const after = words(reworked);
  if (after.length < before.length * LEFT) return false;
  const own = new Set(before);
  const added = after.filter((word) => word.length > SHORT && !own.has(word));
  return added.length <= Math.max(2, after.length * NEW);
}
