import { RATE } from "../listening/sound.js";

const WINDOW = 400;
const HOP = 160;
const BINS = WINDOW / 2 + 1;
export const BANDS = 128;
/** The encoder takes whole seconds of frames, and gives this many embeddings for each. */
const SECOND = RATE / HOP;
const PER_SECOND = 13;
/** The least sound the model takes, in samples. Anything shorter is followed by silence. */
const LEAST = RATE / 2;

export interface Features {
  /** By band, then by frame. */
  values: Float32Array<ArrayBuffer>;
  /** How many frames there are, and how many of them aren't padding. */
  frames: number;
  valid: number;
}

const hann = Float64Array.from(
  { length: WINDOW },
  (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / WINDOW),
);

/** Slaney's mel scale: even up to 1 kHz, and logarithmic from there. */
function toHertz(mel: number): number {
  return mel < 15 ? (mel * 200) / 3 : 1000 * Math.exp(((mel - 15) * Math.log(6.4)) / 27);
}

function toMel(hertz: number): number {
  return hertz < 1000 ? (hertz * 3) / 200 : 15 + (27 * Math.log(hertz / 1000)) / Math.log(6.4);
}

interface Filter {
  from: number;
  weights: number[];
}

const filters: Filter[] = (() => {
  const top = toMel(RATE / 2);
  const edges = Array.from({ length: BANDS + 2 }, (_, i) => toHertz((top * i) / (BANDS + 1)));
  return Array.from({ length: BANDS }, (_, band) => {
    const [low, middle, high] = edges.slice(band, band + 3) as [number, number, number];
    const all = Array.from({ length: BINS }, (_unused, bin) => {
      const hertz = (bin * RATE) / WINDOW;
      const slope = Math.min((hertz - low) / (middle - low), (high - hertz) / (high - middle));
      return (Math.max(0, slope) * 2) / (high - low);
    });
    const from = Math.max(
      0,
      all.findIndex((w) => w > 0),
    );
    return { from, weights: all.slice(from, all.findLastIndex((w) => w > 0) + 1) };
  });
})();

const cosines = Float64Array.from({ length: WINDOW }, (_, i) =>
  Math.cos((2 * Math.PI * i) / WINDOW),
);
const sines = Float64Array.from(
  { length: WINDOW },
  (_, i) => -Math.sin((2 * Math.PI * i) / WINDOW),
);

/** The Fourier transform of every `step`th sample from `at`, halved for as long as it's even. */
function transform(
  input: Float64Array,
  at: number,
  step: number,
  re: Float64Array,
  im: Float64Array,
  to: number,
  spare: { re: Float64Array; im: Float64Array },
): void {
  const n = WINDOW / step;
  if (n % 2 === 1) {
    for (let k = 0; k < n; k += 1) {
      let [real, imaginary] = [0, 0];
      for (let i = 0; i < n; i += 1) {
        const turn = (((i * k) % n) * step) % WINDOW;
        const sample = input[at + i * step]!;
        real += sample * cosines[turn]!;
        imaginary += sample * sines[turn]!;
      }
      re[to + k] = real;
      im[to + k] = imaginary;
    }
    return;
  }
  const half = n / 2;
  transform(input, at, step * 2, spare.re, spare.im, to, { re, im });
  transform(input, at + step, step * 2, spare.re, spare.im, to + half, { re, im });
  for (let k = 0; k < half; k += 1) {
    const [c, s] = [cosines[k * step]!, sines[k * step]!];
    const [r, i] = [spare.re[to + half + k]!, spare.im[to + half + k]!];
    const [real, imaginary] = [r * c - i * s, r * s + i * c];
    re[to + k] = spare.re[to + k]! + real;
    im[to + k] = spare.im[to + k]! + imaginary;
    re[to + half + k] = spare.re[to + k]! - real;
    im[to + half + k] = spare.im[to + k]! - imaginary;
  }
}

/** What the model hears of sound, at `RATE`: how loud each band of pitches is, every 10 ms. */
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
  const input = new Float64Array(WINDOW);
  const [re, im] = [new Float64Array(WINDOW), new Float64Array(WINDOW)];
  const spare = { re: new Float64Array(WINDOW), im: new Float64Array(WINDOW) };
  const power = new Float64Array(BINS);
  let loudest = -Infinity;
  for (let frame = 0; frame < valid; frame += 1) {
    const from = frame * HOP - WINDOW / 2;
    for (let i = 0; i < WINDOW; i += 1) input[i] = sample(from + i) * hann[i]!;
    transform(input, 0, 1, re, im, 0, spare);
    for (let bin = 0; bin < BINS; bin += 1) power[bin] = re[bin]! ** 2 + im[bin]! ** 2;
    for (const [band, filter] of filters.entries()) {
      let sum = 0;
      for (let i = 0; i < filter.weights.length; i += 1) {
        sum += filter.weights[i]! * power[filter.from + i]!;
      }
      const loud = Math.log10(Math.max(sum, 1e-10));
      loudest = Math.max(loudest, loud);
      values[band * frames + frame] = loud;
    }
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
