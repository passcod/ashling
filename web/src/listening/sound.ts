/** What recognition works at, in samples a second. */
export const RATE = 16_000;
/** The least sound worth having recognised, in seconds. */
const LEAST = 0.3;

/** Makes a sound file of samples. */
export function wav(samples: Int16Array<ArrayBuffer>, rate: number): Blob {
  const header = new DataView(new ArrayBuffer(44));
  const text = (at: number, what: string) =>
    [...what].forEach((c, i) => header.setUint8(at + i, c.codePointAt(0)!));
  text(0, "RIFF");
  header.setUint32(4, 36 + samples.byteLength, true);
  text(8, "WAVEfmt ");
  header.setUint32(16, 16, true);
  // Whole numbers, on one channel, of two bytes each.
  header.setUint16(20, 1, true);
  header.setUint16(22, 1, true);
  header.setUint32(24, rate, true);
  header.setUint32(28, rate * 2, true);
  header.setUint16(32, 2, true);
  header.setUint16(34, 16, true);
  text(36, "data");
  header.setUint32(40, samples.byteLength, true);
  return new Blob([header, samples], { type: "audio/wav" });
}

/** Whether there's enough sound to have it recognised. */
export function enough(samples: Int16Array): boolean {
  return samples.length >= LEAST * RATE;
}

/** The samples of a recording at `RATE`, from some way through it, in milliseconds. */
export async function samplesOf(recording: Blob, through = 0): Promise<Int16Array<ArrayBuffer>> {
  const reader = new OfflineAudioContext(1, 1, RATE);
  const sound = await reader.decodeAudioData(await recording.arrayBuffer());
  const from = Math.min(sound.length, Math.round((through * RATE) / 1000));
  const samples = new Int16Array(sound.length - from);
  for (let c = 0; c < sound.numberOfChannels; c += 1) {
    const channel = sound.getChannelData(c);
    for (let i = 0; i < samples.length; i += 1) {
      const sample = Math.max(-1, Math.min(1, channel[from + i]!));
      samples[i]! += (sample * 32767) / sound.numberOfChannels;
    }
  }
  return samples;
}

/** The sound of a recording from some way through it, in milliseconds, if there's more. */
export async function after(recording: Blob, through: number): Promise<Blob | undefined> {
  const samples = await samplesOf(recording, through);
  return enough(samples) ? wav(samples, RATE) : undefined;
}
