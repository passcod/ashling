import { RATE } from "../listening/sound.js";

/** How much sound to tell the loudness of at once, in samples. */
const FRAME = 0.03 * RATE;
/** How far from quiet to loud something has to be to be speech. */
const SPEECH = 0.08;
/** How much louder than quiet speech has to be, for the two to be told apart. */
const LOUDER = 3;
/** What is never louder than this is quiet, where nothing louder tells the two apart. */
const QUIET = 100;
/** The least speech there has to be, and how much to keep around it, in seconds. */
const LEAST = 0.12;
const AROUND = 0.5;

function loudness(sound: Int16Array): number[] {
  const loud = [];
  for (let at = 0; at < sound.length; at += FRAME) {
    const frame = sound.subarray(at, at + FRAME);
    let sum = 0;
    for (const sample of frame) sum += sample ** 2;
    loud.push(Math.sqrt(sum / frame.length));
  }
  return loud;
}

/** How loud something in a sound has to be to be speech, or nothing where all of it may be. */
export function threshold(sound: Int16Array): number | undefined {
  const sorted = loudness(sound).toSorted((a, b) => a - b);
  const quiet = Math.max(1, sorted[Math.floor(sorted.length * 0.1)] ?? 0);
  const loud = sorted[Math.floor(sorted.length * 0.98)] ?? 0;
  if (loud >= quiet * LOUDER) return quiet + SPEECH * (loud - quiet);
  return loud <= QUIET ? Infinity : undefined;
}

// spec: DIC#recognition-in-the-browser
/**
 * Part of a sound without the quiet before and after what is said in it, or nothing if nothing is.
 * Models make up words for quiet, or repeat the names they were told to expect.
 */
export function spoken(
  piece: Int16Array<ArrayBuffer>,
  enough: number | undefined,
): Int16Array<ArrayBuffer> | undefined {
  if (enough === undefined) return piece;
  const loud = loudness(piece).map((l) => l > enough);
  if (loud.filter(Boolean).length * FRAME < LEAST * RATE) return undefined;
  const from = loud.indexOf(true) * FRAME - AROUND * RATE;
  const to = (loud.lastIndexOf(true) + 1) * FRAME + AROUND * RATE;
  return piece.subarray(Math.max(0, from), Math.min(piece.length, to));
}
