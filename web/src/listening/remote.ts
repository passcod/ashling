import type { Live } from "./live.js";

/** How much sound to send at once, in seconds. */
const SEND = 0.5;
/** How long to wait before connecting again, in milliseconds, and the longest that can become. */
const RETRY = 1000;
const MOST = 30_000;
/** What the server says when trying again won't help. */
const USED_UP = 4000;

// spec: DIC#writing-while-recording
/** Has sound recognised through the server as it is made. */
export class Remote implements Live {
  private socket: WebSocket | undefined;
  private retry: ReturnType<typeof setTimeout> | undefined;
  private wait = RETRY;
  private unsent: Int16Array[] = [];
  /** What is settled and what isn't of the passage being spoken. */
  private settled = "";
  private latest = "";
  /** How many times something is yet to be settled of a passage that ended. */
  private settling = 0;
  private stopped = false;

  constructor(
    private readonly names: string,
    private readonly rate: number,
    private readonly changed: () => void,
  ) {
    this.connect();
  }

  get heard(): string {
    return [this.settled, this.latest].filter(Boolean).join(" ");
  }

  get punctuated(): string | undefined {
    return this.socket?.readyState === WebSocket.OPEN ? this.heard : undefined;
  }

  add(samples: Int16Array): void {
    if (this.socket?.readyState !== WebSocket.OPEN) return;
    this.unsent.push(samples);
    const length = this.unsent.reduce((sum, { length: n }) => sum + n, 0);
    if (length >= SEND * this.rate) this.flush();
  }

  next(): void {
    if (this.socket?.readyState === WebSocket.OPEN) {
      this.flush();
      this.socket.send("settle");
      this.settling += 1;
    }
    this.settled = "";
    this.latest = "";
  }

  stop(): void {
    this.stopped = true;
    clearTimeout(this.retry);
    this.socket?.close();
  }

  private flush(): void {
    if (this.unsent.length === 0) return;
    this.socket?.send(new Blob(this.unsent as Int16Array<ArrayBuffer>[]));
    this.unsent = [];
  }

  private connect(): void {
    const asked = new URLSearchParams({ rate: String(this.rate), names: this.names });
    const address = new URL(`../api/transcripts/live?${asked}`, document.baseURI);
    address.protocol = address.protocol === "http:" ? "ws:" : "wss:";
    const socket = new WebSocket(address);
    this.socket = socket;
    this.unsent = [];
    socket.addEventListener("message", ({ data }: MessageEvent<string>) => {
      this.wait = RETRY;
      const { heard, settled } = JSON.parse(data) as { heard: string; settled: boolean };
      // What is left to come of a passage that ended.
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
      this.changed();
    });
    socket.addEventListener("close", ({ code }) => {
      if (this.stopped || this.socket !== socket) return;
      this.settling = 0;
      // What wasn't settled can't be any more, but is still what was heard.
      this.settled = this.heard;
      this.latest = "";
      if (code === USED_UP) return;
      this.retry = setTimeout(() => this.connect(), this.wait);
      this.wait = Math.min(MOST, this.wait * 2);
    });
  }
}
