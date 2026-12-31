import { RATE } from "../listening/sound.js";
import { BANDS, HOP, Spectrum, WINDOW } from "./spectrum.js";

/** The encoder takes whole seconds of frames, and gives this many embeddings for each. */
const SECOND = RATE / HOP;
const PER_SECOND = 13;
/** The least sound the model takes, in samples. Anything shorter is followed by silence. */
const LEAST = RATE / 2;

const spectrum = new Spectrum(WINDOW, true);

export interface Features {
  /** By band, then by frame. */
  values: Float32Array<ArrayBuffer>;
  /** How many frames there are, and how many of them aren't padding. */
  frames: number;
  valid: number;
}

/** What Qwen3-ASR hears of sound, at `RATE`. */
export function features(sound: Int16Array): Features {
  const length = Math.max(sound.length, LEAST);
  const valid = Math.floor(length / HOP);
  const frames = Math.ceil(valid / SECOND) * SECOND;
  const values = new Float32Array(BANDS * frames);

  const sample = (i: number) => {
    // The sound is reflected at either end.
    const within = i < 0 ? -i : i >= length ? 2 * (length - 1) - i : i;
    return (sound[within] ?? 0) / 32768;
  };
  let loudest = -Infinity;
  for (let frame = 0; frame < valid; frame += 1) {
    spectrum.around(sample, frame * HOP, (band, power) => {
      const loud = Math.log10(Math.max(power, 1e-10));
      loudest = Math.max(loudest, loud);
      values[band * frames + frame] = loud;
    });
  }
  for (let band = 0; band < BANDS; band += 1) {
    for (let frame = 0; frame < valid; frame += 1) {
      const i = band * frames + frame;
      values[i] = (Math.max(values[i]!, loudest - 8) + 4) / 4;
    }
  }
  return { values, frames, valid };
}

/** How many embeddings the encoder makes of this many frames, apart from any for padding. */
export function embeddings(valid: number): number {
  let rest = valid % SECOND;
  for (let i = 0; i < 3; i += 1) rest = Math.ceil(rest / 2);
  return Math.floor(valid / SECOND) * PER_SECOND + rest;
}
