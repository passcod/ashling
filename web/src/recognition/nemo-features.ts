import { BANDS, HOP, Spectrum } from "./spectrum.js";

/** How much of each sample is taken off the next, which brings out the higher pitches. */
const EMPHASIS = 0.97;
/** So that silence has a logarithm, and bands that never change can be divided by. */
const FLOOR = 2 ** -24;
const LEAST_SPREAD = 1e-5;

const spectrum = new Spectrum(512, false);

export interface Features {
  /** By frame, then by band. */
  values: Float32Array<ArrayBuffer>;
  frames: number;
}

/** What Cohere Transcribe and Parakeet hear of sound, at `RATE`: each band compared with its usual loudness. */
export function features(sound: Int16Array): Features {
  const frames = Math.floor(sound.length / HOP);
  const values = new Float32Array(frames * BANDS);
  const raw = (i: number) => (sound[i] ?? 0) / 32768;
  const sample = (i: number) => {
    if (i < 0 || i >= sound.length) return 0;
    return i === 0 ? raw(0) : raw(i) - EMPHASIS * raw(i - 1);
  };
  for (let frame = 0; frame < frames; frame += 1) {
    spectrum.around(sample, frame * HOP, (band, power) => {
      values[frame * BANDS + band] = Math.log(power + FLOOR);
    });
  }
  for (let band = 0; band < BANDS; band += 1) {
    let sum = 0;
    for (let i = band; i < values.length; i += BANDS) sum += values[i]!;
    const mean = sum / frames;
    let squares = 0;
    for (let i = band; i < values.length; i += BANDS) squares += (values[i]! - mean) ** 2;
    const spread = Math.sqrt(squares / (frames - 1)) + LEAST_SPREAD;
    for (let i = band; i < values.length; i += BANDS) values[i] = (values[i]! - mean) / spread;
  }
  return { values, frames };
}
