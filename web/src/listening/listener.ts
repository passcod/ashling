import capture from "./capture.js?url&no-inline";
import type { Live, Preview } from "./live.js";
import { Passages } from "./passages.js";
import { RATE, wav } from "./sound.js";

/** How far the sound heard can fall behind the time that passed, in milliseconds. */
const BEHIND = 1500;
/** How long to wait for the first sound, in milliseconds. */
const FIRST = 1500;

export interface Part {
  sound: Blob;
  /** Whether there may be words in it. */
  spoken: boolean;
  /** How far through the recording it goes, in milliseconds. */
  through: number;
  last: boolean;
}

interface Heard {
  samples: Int16Array<ArrayBuffer>;
  at: number;
}

export interface Hearing {
  /** Called with what was heard of the parts that aren't done yet, first to last. */
  heard: (texts: string[]) => void;
  /** Called with each part of the recording once it ends. */
  part: (part: Part) => void;
}

// spec: DIC#writing-while-recording
/** Listens to a recording as it is made: has it recognised for a preview, and splits it up. */
export class Listener {
  private readonly passages: Passages;
  private readonly live: Live | undefined;
  /** What was heard of the parts that ended and aren't done yet. */
  private ended: string[] = [];
  private began: number | undefined;
  /** When the latest sound was made. */
  private latestAt = 0;
  private first: () => void = () => {};
  private readonly sounding = new Promise<void>((resolve) => (this.first = resolve));
  private stopped = false;

  private constructor(
    private readonly context: AudioContext,
    preview: Preview | undefined,
    /** When the recording started. */
    private readonly startedAt: number,
    private readonly hearing: Hearing,
  ) {
    this.passages = new Passages(context.sampleRate);
    this.live = preview?.(context.sampleRate, () => this.tell());
  }

  static async start(
    microphone: MediaStream,
    preview: Preview | undefined,
    startedAt: number,
    hearing: Hearing,
  ): Promise<Listener> {
    let context = new AudioContext({ sampleRate: RATE });
    let source: MediaStreamAudioSourceNode;
    try {
      source = context.createMediaStreamSource(microphone);
    } catch {
      // Not every browser converts between rates.
      void context.close();
      context = new AudioContext();
      source = context.createMediaStreamSource(microphone);
    }
    const listener = new Listener(context, preview, startedAt, hearing);
    try {
      await context.audioWorklet.addModule(capture);
      const node = new AudioWorkletNode(context, "capture", { numberOfOutputs: 0 });
      node.port.addEventListener("message", ({ data }: MessageEvent<Heard>) => listener.hear(data));
      node.port.start();
      source.connect(node);
      void context.resume();
    } catch (error) {
      void context.close();
      listener.live?.stop();
      throw error;
    }
    // So that nothing said once the editor shows that it's recording is missed.
    await Promise.race([listener.sounding, new Promise((late) => setTimeout(late, FIRST))]);
    return listener;
  }

  /** Whether some of the sound was missed, so that what parts there are can't be relied on. */
  get missed(): boolean {
    const heard = (this.passages.heard / this.context.sampleRate) * 1000;
    return this.began === undefined || this.latestAt - this.began - heard > BEHIND;
  }

  /** Takes note of the first part that isn't done yet being done. */
  done(): void {
    this.ended.shift();
    this.tell();
  }

  /** Stops listening, which ends the last part. */
  stop(): void {
    if (this.stopped) return;
    this.stopped = true;
    this.latestAt = Date.now();
    // What it heard has to stay in sight until the last part is written.
    this.end(this.passages.end(), true);
    this.live?.stop();
    void this.context.close();
  }

  private hear({ samples, at }: Heard): void {
    if (this.stopped) return;
    this.began ??= at - (samples.length / this.context.sampleRate) * 1000;
    this.latestAt = at;
    this.first();
    const passage = this.passages.add(samples, this.live?.punctuated);
    this.live?.add(samples, this.passages.spoken);
    if (passage) this.end(passage, false);
  }

  private end(passage: ReturnType<Passages["end"]>, last: boolean): void {
    const rate = this.context.sampleRate;
    this.ended.push(this.live?.heard ?? "");
    if (!last) this.live?.next();
    this.tell(last);
    const late = (this.began ?? this.startedAt) - this.startedAt;
    this.hearing.part({
      sound: wav(passage.samples, rate),
      spoken: passage.spoken,
      through: Math.round(Math.max(0, late) + (passage.to / rate) * 1000),
      last,
    });
  }

  private tell(ended = false): void {
    const current = ended ? "" : (this.live?.heard ?? "");
    this.hearing.heard([...this.ended, current].filter(Boolean));
  }
}
