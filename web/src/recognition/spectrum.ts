import { RATE } from "../listening/sound.js";

/** How far apart frames are, in samples: 10 ms. */
export const HOP = 160;
export const BANDS = 128;
/** How much of the sound a frame is of, in samples. */
export const WINDOW = 400;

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

function filtersFor(size: number): Filter[] {
  const top = toMel(RATE / 2);
  const edges = Array.from({ length: BANDS + 2 }, (_, i) => toHertz((top * i) / (BANDS + 1)));
  return Array.from({ length: BANDS }, (_, band) => {
    const [low, middle, high] = edges.slice(band, band + 3) as [number, number, number];
    const all = Array.from({ length: size / 2 + 1 }, (_unused, bin) => {
      const hertz = (bin * RATE) / size;
      const slope = Math.min((hertz - low) / (middle - low), (high - hertz) / (high - middle));
      return (Math.max(0, slope) * 2) / (high - low);
    });
    const from = Math.max(
      0,
      all.findIndex((w) => w > 0),
    );
    return { from, weights: all.slice(from, all.findLastIndex((w) => w > 0) + 1) };
  });
}

interface Complex {
  re: Float64Array;
  im: Float64Array;
}

function complex(size: number): Complex {
  return { re: new Float64Array(size), im: new Float64Array(size) };
}

/** Finds how loud each band of pitches is in some sound. */
export class Spectrum {
  private readonly filters: Filter[];
  private readonly hann: Float64Array;
  private readonly turns: Complex;
  private readonly input: Float64Array;
  private readonly output: Complex;
  private readonly spare: Complex;

  /** Of a transform of `size` samples, and a window that is `even` when it could be repeated. */
  constructor(
    private readonly size: number,
    even: boolean,
  ) {
    this.filters = filtersFor(size);
    const around = even ? WINDOW : WINDOW - 1;
    this.hann = Float64Array.from(
      { length: WINDOW },
      (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / around),
    );
    const turn = (i: number) => (2 * Math.PI * i) / size;
    this.turns = {
      re: Float64Array.from({ length: size }, (_, i) => Math.cos(turn(i))),
      im: Float64Array.from({ length: size }, (_, i) => -Math.sin(turn(i))),
    };
    this.input = new Float64Array(size);
    this.output = complex(size);
    this.spare = complex(size);
  }

  /** Tells how loud each band is around a place in the sound. */
  around(sample: (i: number) => number, middle: number, tell: (b: number, l: number) => void) {
    const { input, output, size } = this;
    const margin = (size - WINDOW) / 2;
    for (let i = 0; i < WINDOW; i += 1) {
      input[margin + i] = sample(middle - WINDOW / 2 + i) * this.hann[i]!;
    }
    this.transform(0, 1, output, 0, this.spare);
    for (const [band, { from, weights }] of this.filters.entries()) {
      let sum = 0;
      for (let i = 0; i < weights.length; i += 1) {
        sum += weights[i]! * (output.re[from + i]! ** 2 + output.im[from + i]! ** 2);
      }
      tell(band, sum);
    }
  }

  /** The Fourier transform of every `step`th sample from `at`, halved for as long as it's even. */
  private transform(at: number, step: number, out: Complex, to: number, spare: Complex): void {
    const { input, size, turns } = this;
    const n = size / step;
    if (n % 2 === 1) {
      for (let k = 0; k < n; k += 1) {
        let [real, imaginary] = [0, 0];
        for (let i = 0; i < n; i += 1) {
          const turn = (((i * k) % n) * step) % size;
          const sample = input[at + i * step]!;
          real += sample * turns.re[turn]!;
          imaginary += sample * turns.im[turn]!;
        }
        out.re[to + k] = real;
        out.im[to + k] = imaginary;
      }
      return;
    }
    const half = n / 2;
    this.transform(at, step * 2, spare, to, out);
    this.transform(at + step, step * 2, spare, to + half, out);
    for (let k = 0; k < half; k += 1) {
      const [c, s] = [turns.re[k * step]!, turns.im[k * step]!];
      const [r, i] = [spare.re[to + half + k]!, spare.im[to + half + k]!];
      const [real, imaginary] = [r * c - i * s, r * s + i * c];
      out.re[to + k] = spare.re[to + k]! + real;
      out.im[to + k] = spare.im[to + k]! + imaginary;
      out.re[to + half + k] = spare.re[to + k]! - real;
      out.im[to + half + k] = spare.im[to + k]! - imaginary;
    }
  }
}
