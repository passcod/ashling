import { finished, request } from "./database.js";

const DATABASE = "ashling-recordings";
const RECORDINGS = "recordings";
/** The sound itself, by recording and place in it. */
const PARTS = "parts";

/** How much of a recording can be lost if the browser stops, in milliseconds. */
const PART = 2000;

export interface Recording {
  id: string;
  /** The name of the file it came from, or empty if it was made here. */
  name: string;
  at: number;
  type: string;
  /** In milliseconds, or none if it isn't known. */
  length?: number;
  /** The document it belongs to. */
  document?: string;
  /** What was heard in it, once transcribed. */
  transcript?: string;
  /** Whether its transcript was put in the document. */
  placed?: boolean;
}

function wholeOf(id: string): IDBKeyRange {
  return IDBKeyRange.bound([id], [id, []]);
}

// spec: DIC#recordings
/** The recordings kept in this browser, apart from documents so that neither holds up the other. */
export class Recordings {
  private static opened: Promise<Recordings> | undefined;

  private constructor(private readonly db: IDBDatabase) {}

  /** Opened when first needed, and then for as long as the editor is. */
  static all(): Promise<Recordings> {
    this.opened ??= this.open().catch((error: unknown) => {
      this.opened = undefined;
      throw error;
    });
    return this.opened;
  }

  private static async open(): Promise<Recordings> {
    const req = indexedDB.open(DATABASE, 1);
    req.addEventListener("upgradeneeded", () => {
      req.result.createObjectStore(RECORDINGS, { keyPath: "id" });
      req.result.createObjectStore(PARTS);
    });
    return new Recordings(await request(req));
  }

  async list(): Promise<Recording[]> {
    const all: Recording[] = await request(
      this.db.transaction(RECORDINGS).objectStore(RECORDINGS).getAll(),
    );
    return all.toSorted((a, b) => b.at - a.at);
  }

  /** Adds what follows on from the parts already there, and says what is now known of it. */
  keep(recording: Recording, from: number, parts: Blob[]): Promise<void> {
    const stores = this.db.transaction([RECORDINGS, PARTS], "readwrite");
    stores.objectStore(RECORDINGS).put(recording);
    parts.forEach((part, i) => stores.objectStore(PARTS).put(part, [recording.id, from + i]));
    return finished(stores);
  }

  async sound({ id, type }: Recording): Promise<Blob> {
    const parts: Blob[] = await request(
      this.db.transaction(PARTS).objectStore(PARTS).getAll(wholeOf(id)),
    );
    return new Blob(parts, { type });
  }

  delete(id: string): Promise<void> {
    const stores = this.db.transaction([RECORDINGS, PARTS], "readwrite");
    stores.objectStore(RECORDINGS).delete(id);
    stores.objectStore(PARTS).delete(wholeOf(id));
    return finished(stores);
  }
}

/** What a recorder has to say for itself. */
export interface Telling {
  /** Called when saving fails, and with nothing once it works again. */
  trouble: (reason: string | undefined) => void;
  /** Called once it has stopped and is saved, with whether the author stopped it. */
  ended: (recording: Recording, asked: boolean) => void;
}

// spec: DIC#recording
/** A recording being made. */
export class Recorder {
  private readonly recording: Recording;
  private readonly recorder: MediaRecorder;
  /** What has been recorded and not saved yet. */
  private waiting: Blob[] = [];
  private kept = 0;
  private saving: Promise<void> = Promise.resolve();
  private failing = false;
  private asked = false;
  private awake: WakeLockSentinel | undefined;

  private constructor(
    private readonly recordings: Recordings,
    private readonly microphone: MediaStream,
    document: string,
    private readonly telling: Telling,
  ) {
    this.recorder = new MediaRecorder(microphone);
    this.recording = {
      id: crypto.randomUUID(),
      name: "",
      at: Date.now(),
      type: this.recorder.mimeType,
      document,
    };
    this.recorder.addEventListener("dataavailable", ({ data }) => {
      if (data.size > 0) this.waiting.push(data);
      this.save();
    });
    this.recorder.addEventListener("stop", () => void this.finish());
  }

  static async start(recordings: Recordings, into: string, telling: Telling): Promise<Recorder> {
    const microphone = await navigator.mediaDevices
      .getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false } })
      .catch((error: unknown) => {
        const name = error instanceof DOMException ? error.name : "";
        if (name === "NotAllowedError") {
          throw new Error("The browser wasn't allowed to use the microphone.");
        }
        if (name === "NotFoundError") throw new Error("There's no microphone to record with.");
        throw error;
      });
    const recorder = new Recorder(recordings, microphone, into, telling);
    recorder.recorder.start(PART);
    void navigator.storage?.persist();
    document.addEventListener("visibilitychange", recorder.stayAwake);
    recorder.stayAwake();
    return recorder;
  }

  /** The browser lets the screen sleep again whenever the page is hidden. */
  private readonly stayAwake = () => {
    if (document.visibilityState !== "visible") return;
    navigator.wakeLock
      ?.request("screen")
      .then((awake) => {
        if (this.recorder.state === "inactive") return awake.release();
        this.awake = awake;
      })
      .catch(() => {});
  };

  get id(): string {
    return this.recording.id;
  }

  get startedAt(): number {
    return this.recording.at;
  }

  stop(): void {
    this.asked = true;
    this.recording.length = Date.now() - this.recording.at;
    if (this.recorder.state !== "inactive") this.recorder.stop();
  }

  /** Saves everything that isn't yet, in order. What fails is tried again with the next part. */
  private save(): void {
    this.saving = this.saving.then(async () => {
      const parts = [...this.waiting];
      if (this.recorder.state !== "inactive")
        this.recording.length = Date.now() - this.recording.at;
      try {
        await this.recordings.keep(this.recording, this.kept, parts);
      } catch (error) {
        this.failing = true;
        this.telling.trouble(error instanceof Error ? error.message : String(error));
        return;
      }
      this.kept += parts.length;
      this.waiting.splice(0, parts.length);
      if (this.failing) {
        this.failing = false;
        this.telling.trouble(undefined);
      }
    });
  }

  private async finish(): Promise<void> {
    document.removeEventListener("visibilitychange", this.stayAwake);
    void this.awake?.release();
    for (const track of this.microphone.getTracks()) track.stop();
    await this.saving;
    while (this.waiting.length > 0) {
      // oxlint-disable-next-line no-await-in-loop -- one try after another
      await new Promise((again) => setTimeout(again, PART));
      this.save();
      // oxlint-disable-next-line no-await-in-loop -- as above
      await this.saving;
    }
    this.telling.ended(this.recording, this.asked);
  }
}
