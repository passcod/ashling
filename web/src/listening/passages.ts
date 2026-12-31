/** How far back to look for how loud speech and silence are, in seconds. */
const LOOK_BACK = 30;
/** How far from silence to speech something has to be to be speech. */
const SPEECH = 0.12;
/** How much louder than silence speech has to be for there to be any. */
const LOUDER = 3;
/** How much speech a passage needs before a pause can end it, in seconds. */
const ENOUGH = 0.4;
/** How much of the pause that ends a passage goes with it at most, in seconds. */
const TAIL = 0.5;

/** A pause this long ends a passage even in the middle of a sentence, in seconds. */
const LONG_PAUSE = 6;
/** From this many seconds on, so does any pause. */
const LONG_PASSAGE = 180;

export interface Passage {
  samples: Int16Array<ArrayBuffer>;
  /** Where it starts and ends, in samples. */
  from: number;
  to: number;
  /** Whether there may be speech in it. */
  spoken: boolean;
}

/** How long a pause between sentences has to be to end a passage, both in seconds. */
function pauseFor(length: number): number {
  if (length < 15) return 3;
  if (length < 45) return 1.2;
  return length < 90 ? 0.8 : 0.5;
}

/** The same where it can't be told whether a sentence has ended. */
function anyPauseFor(length: number): number {
  if (length < 10) return 3;
  if (length < 20) return 1.5;
  if (length < 45) return 0.8;
  return length < 90 ? 0.6 : 0.4;
}

/** Whether something heard so far has come to the end of a sentence. */
export function ends(heard: string): boolean {
  return /(?<!\.\.)[.?!]["”'’)]*$/u.test(heard.trim());
}

// spec: DIC#writing-while-recording
/** Splits sound into passages as it comes. */
export class Passages {
  private chunks: Int16Array[] = [];
  private from = 0;
  private total = 0;
  private loudness: number[] = [];
  private speech = 0;
  /** Where the pause that is going on began. */
  private quiet: number | undefined;

  constructor(private readonly rate: number) {}

  /** How much sound there has been, in samples. */
  get heard(): number {
    return this.total;
  }

  /** Whether there may be speech in the passage so far. */
  get spoken(): boolean {
    return this.speech > 0;
  }

  /**
   * Adds sound, and returns the passage that this ends, if it does.
   * `heard` is what has been recognised of the passage so far, if anything recognises it.
   */
  add(chunk: Int16Array, heard: string | undefined): Passage | undefined {
    this.chunks.push(chunk);
    const began = this.total;
    this.total += chunk.length;
    if (this.speaks(chunk)) {
      this.speech += chunk.length / this.rate;
      this.quiet = undefined;
      return undefined;
    }
    this.quiet ??= began;
    if (this.speech < ENOUGH) return undefined;

    const pause = (this.total - this.quiet) / this.rate;
    const length = (this.quiet - this.from) / this.rate;
    const needed = heard === undefined ? anyPauseFor(length) : pauseFor(length);
    const ended =
      pause >= LONG_PAUSE ||
      (pause >= needed && (heard === undefined || ends(heard))) ||
      (length >= LONG_PASSAGE && pause >= needed);
    if (!ended) return undefined;
    return this.cut(this.quiet + Math.round(Math.min(pause / 2, TAIL) * this.rate));
  }

  /** The last passage: everything that is left. */
  end(): Passage {
    return this.cut(this.total);
  }

  private speaks(chunk: Int16Array): boolean {
    let sum = 0;
    for (const sample of chunk) sum += sample * sample;
    const loud = Math.sqrt(sum / chunk.length);
    this.loudness.push(loud);
    if (this.loudness.length > (LOOK_BACK * this.rate) / chunk.length) this.loudness.shift();
    const sorted = this.loudness.toSorted((a, b) => a - b);
    const silence = Math.max(1, sorted[Math.floor(sorted.length * 0.1)] ?? 0);
    const speech = sorted[Math.floor(sorted.length * 0.9)] ?? 0;
    return speech >= LOUDER * silence && loud > silence + SPEECH * (speech - silence);
  }

  private cut(to: number): Passage {
    const all = new Int16Array(this.total - this.from);
    let at = 0;
    for (const chunk of this.chunks) {
      all.set(chunk, at);
      at += chunk.length;
    }
    const length = to - this.from;
    const passage = {
      samples: all.slice(0, length),
      from: this.from,
      to,
      spoken: this.speech > 0,
    };
    this.chunks = length < all.length ? [all.slice(length)] : [];
    this.from = to;
    this.speech = 0;
    if (this.quiet !== undefined) this.quiet = to;
    return passage;
  }
}
