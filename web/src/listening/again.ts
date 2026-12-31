import { quietest } from "../recognition/pieces.js";
import type { Live } from "./live.js";
import { RATE, enough, samplesOf, wav } from "./sound.js";

/** Recognises sound at `RATE`, or returns nothing if something else had to go first. */
export type Recognise = (sound: Int16Array<ArrayBuffer>) => Promise<string | undefined>;

export interface Pace {
  /** How often to recognise what is being said, in seconds, if that's fast enough. */
  every: number;
  /** The most sound to go back over each time, in seconds. */
  window: number;
}

/** What was recognised of a passage, and the sound that is yet to be settled. */
interface Passage {
  chunks: Int16Array<ArrayBuffer>[];
  length: number;
  settled: string;
  latest: string;
}

function started(): Passage {
  return { chunks: [], length: 0, settled: "", latest: "" };
}

// spec: DIC#writing-while-recording
/** Recognises sound as it is made by going over the latest of it again and again. */
export class Again implements Live {
  /** Each time ends in a full stop, whether or not the sentence has ended. */
  readonly punctuated = undefined;
  private passage = started();
  private spoken = false;
  /** Whether there's sound that hasn't been gone over. */
  private more = false;
  private working = false;
  private readonly ticking: ReturnType<typeof setInterval>;

  constructor(
    private readonly recognise: Recognise,
    private readonly pace: Pace,
    private readonly rate: number,
    private readonly changed: () => void,
  ) {
    this.ticking = setInterval(() => void this.hear(), pace.every * 1000);
  }

  get heard(): string {
    return [this.passage.settled, this.passage.latest].filter(Boolean).join(" ");
  }

  add(samples: Int16Array<ArrayBuffer>, spoken: boolean): void {
    this.passage.chunks.push(samples);
    this.passage.length += samples.length;
    this.spoken = spoken;
    this.more = true;
  }

  next(): void {
    this.passage = started();
    this.spoken = false;
    this.more = false;
  }

  stop(): void {
    clearInterval(this.ticking);
    this.next();
  }

  private async hear(): Promise<void> {
    if (this.working || !this.spoken || !this.more) return;
    this.working = true;
    this.more = false;
    const { passage } = this;
    try {
      const all = await this.sound(passage);
      const most = this.pace.window * RATE;
      if (all.length > most) {
        const to = Math.round(quietest(all, most / 2, most));
        const text = await this.recognise(all.slice(0, to));
        if (text === undefined) return;
        passage.settled = [passage.settled, text].filter(Boolean).join(" ");
        passage.latest = "";
        this.forget(passage, Math.round((to * this.rate) / RATE));
        // What is left is gone over next time.
        this.more = true;
      } else if (enough(all)) {
        passage.latest = (await this.recognise(all)) ?? passage.latest;
      }
      if (passage === this.passage) this.changed();
    } catch (error) {
      console.warn("What is being said couldn't be recognised.", error);
    } finally {
      this.working = false;
    }
  }

  private joined({ chunks, length }: Passage): Int16Array<ArrayBuffer> {
    const all = new Int16Array(length);
    let at = 0;
    for (const chunk of chunks) {
      all.set(chunk, at);
      at += chunk.length;
    }
    return all;
  }

  private async sound(passage: Passage): Promise<Int16Array<ArrayBuffer>> {
    const all = this.joined(passage);
    return this.rate === RATE ? all : samplesOf(wav(all, this.rate));
  }

  /** Drops sound that was settled, but not what came in meanwhile. */
  private forget(passage: Passage, count: number): void {
    const rest = this.joined(passage).slice(count);
    passage.chunks = [rest];
    passage.length = rest.length;
  }
}
