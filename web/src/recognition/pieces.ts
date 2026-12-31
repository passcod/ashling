import { RATE } from "../listening/sound.js";

/** How long that has to be quiet for, in seconds. */
const QUIET = 0.2;

/** The middle of the quietest moment between two places, in samples. */
export function quietest(sound: Int16Array, from: number, to: number): number {
  const length = QUIET * RATE;
  let [best, least] = [to, Infinity];
  for (let at = from; at + length <= to; at += length / 4) {
    let sum = 0;
    for (let i = at; i < at + length; i += 1) sum += sound[i]! ** 2;
    if (sum < least) [best, least] = [at + length / 2, sum];
  }
  return best;
}

/** Sound in pieces of at most `most` seconds, cut where it's quiet in the last `look` of those. */
export function pieces(
  sound: Int16Array<ArrayBuffer>,
  most: number,
  look: number,
): Int16Array<ArrayBuffer>[] {
  const cut = [];
  let from = 0;
  while (sound.length - from > most * RATE) {
    const to = quietest(sound, from + (most - look) * RATE, from + most * RATE);
    cut.push(sound.subarray(from, to));
    from = to;
  }
  return [...cut, sound.subarray(from)];
}
