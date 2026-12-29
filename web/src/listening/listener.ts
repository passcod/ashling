import capture from "./capture.js?url&no-inline";
import { Passages } from "./passages.js";
import { RATE, wav } from "./sound.js";

/** How much sound to send at once, in seconds. */
const SEND = 0.5;
/** How long to wait before connecting again, in milliseconds, and the longest that can become. */
const RETRY = 1000;
const MOST = 30_000;
/** How far the sound heard can fall behind the time that passed, in milliseconds. */
const BEHIND = 1500;
/** How long to wait for the first sound, in milliseconds. */
const FIRST = 1500;
/** What the server says when trying again won't help. */
const USED_UP = 4000;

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
  private socket: WebSocket | undefined;
  private retry: ReturnType<typeof setTimeout> | undefined;
  private wait = RETRY;
  private unsent: Int16Array[] = [];
  /** What was heard of the parts that ended and aren't done yet. */
  private ended: string[] = [];
  /** What is settled and what isn't of the part being spoken. */
  private settled = "";
  private latest = "";
  /** How many times something is yet to be settled of a part that ended. */
  private settling = 0;
  private began: number | undefined;
  /** When the latest sound was made. */
  private latestAt = 0;
  private first: () => void = () => {};
  private readonly sounding = new Promise<void>((resolve) => (this.first = resolve));
  private stopped = false;

  private constructor(
    private readonly context: AudioContext,
    private readonly names: string,
    /** When the recording started. */
    private readonly startedAt: number,
    private readonly hearing: Hearing,
  ) {
    this.passages = new Passages(context.sampleRate);
  }

  static async start(
    microphone: MediaStream,
    names: string,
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
    const listener = new Listener(context, names, startedAt, hearing);
    try {
      await context.audioWorklet.addModule(capture);
      const node = new AudioWorkletNode(context, "capture", { numberOfOutputs: 0 });
      node.port.addEventListener("message", ({ data }: MessageEvent<Heard>) => listener.hear(data));
      node.port.start();
      source.connect(node);
      void context.resume();
    } catch (error) {
      void context.close();
      throw error;
    }
    listener.connect();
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
    clearTimeout(this.retry);
    this.socket?.close();
    this.latestAt = Date.now();
    this.end(this.passages.end(), true);
    void this.context.close();
  }

  private hear({ samples, at }: Heard): void {
    if (this.stopped) return;
    this.began ??= at - (samples.length / this.context.sampleRate) * 1000;
    this.latestAt = at;
    this.first();
    this.send(samples);
    const live = this.socket?.readyState === WebSocket.OPEN;
    const passage = this.passages.add(samples, live ? this.current() : undefined);
    if (passage) this.end(passage, false);
  }

  private end(passage: ReturnType<Passages["end"]>, last: boolean): void {
    const rate = this.context.sampleRate;
    if (!last && this.socket?.readyState === WebSocket.OPEN) {
      this.flush();
      this.socket.send("settle");
      this.settling += 1;
    }
    this.ended.push(this.current());
    this.settled = "";
    this.latest = "";
    this.tell();
    const late = (this.began ?? this.startedAt) - this.startedAt;
    this.hearing.part({
      sound: wav(passage.samples, rate),
      spoken: passage.spoken,
      through: Math.round(Math.max(0, late) + (passage.to / rate) * 1000),
      last,
    });
  }

  private current(): string {
    return [this.settled, this.latest].filter(Boolean).join(" ");
  }

  private tell(): void {
    this.hearing.heard([...this.ended, this.current()].filter(Boolean));
  }

  private send(samples: Int16Array): void {
    if (this.socket?.readyState !== WebSocket.OPEN) return;
    this.unsent.push(samples);
    const length = this.unsent.reduce((sum, { length: n }) => sum + n, 0);
    if (length >= SEND * this.context.sampleRate) this.flush();
  }

  private flush(): void {
    if (this.unsent.length === 0) return;
    this.socket?.send(new Blob(this.unsent as Int16Array<ArrayBuffer>[]));
    this.unsent = [];
  }

  private connect(): void {
    const asked = new URLSearchParams({
      rate: String(this.context.sampleRate),
      names: this.names,
    });
    const address = new URL(`../api/transcripts/live?${asked}`, document.baseURI);
    address.protocol = address.protocol === "http:" ? "ws:" : "wss:";
    const socket = new WebSocket(address);
    this.socket = socket;
    this.unsent = [];
    socket.addEventListener("message", ({ data }: MessageEvent<string>) => {
      this.wait = RETRY;
      const { heard, settled } = JSON.parse(data) as { heard: string; settled: boolean };
      // What is left to come of a part that ended.
      if (this.settling > 0) {
        if (settled) this.settling -= 1;
        return;
      }
      if (settled) {
        this.settled = [this.settled, heard.trim()].filter(Boolean).join(" ");
        this.latest = "";
      } else {
        this.latest = heard.trim();
      }
      this.tell();
    });
    socket.addEventListener("close", ({ code }) => {
      if (this.stopped || this.socket !== socket) return;
      this.settling = 0;
      // What wasn't settled can't be any more, but is still what was heard.
      this.settled = this.current();
      this.latest = "";
      if (code === USED_UP) return;
      this.retry = setTimeout(() => this.connect(), this.wait);
      this.wait = Math.min(MOST, this.wait * 2);
    });
  }
}
