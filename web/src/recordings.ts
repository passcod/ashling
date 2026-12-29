import { finished, request } from "./database.js";
import type { Aside } from "./pkg/ashling_wasm.js";

const DATABASE = "ashling-recordings";
const RECORDINGS = "recordings";
/** The sound itself, by recording and place in it. */
const PARTS = "parts";

/** How much of a recording can be lost if the browser stops, in milliseconds. */
const PART = 2000;

/** What is known of a recording, in the account as here. */
export interface About {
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
  /** How much of it that covers, in milliseconds, or none if that's all of it. */
  through?: number;
  /** How many characters of that were put in the document, if only some were. */
  put?: number;
  /** What in it isn't meant for the text, once that has been asked. */
  marks?: Aside[];
  /** Whether its transcript was put in the document. */
  placed?: boolean;
}

export interface Recording extends About {
  id: string;
  /** Goes up when what is known of it changes here. */
  changed?: number;
  /** What is in the account. */
  synced?: { account: string; version: string; at: number };
  /** Whether it's deleted, and stays only until the account knows. */
  deleted?: boolean;
}

/** What to change, with nothing for what isn't known any more. */
export type Revision = { [K in keyof About]?: About[K] | undefined };

function revise(recording: Recording, revision: Revision): void {
  Object.assign(recording, revision);
  for (const [key, value] of Object.entries(revision)) {
    if (value === undefined) Reflect.deleteProperty(recording, key);
  }
}

/** Whether something about it isn't in the account yet. */
export function unsent({ changed = 0, synced }: Recording): boolean {
  return changed !== synced?.at;
}

/** Whether only some of what it says is in the text. */
export function partial({ placed, put, through }: Recording): boolean {
  return placed === true && (put !== undefined || through !== undefined);
}

/** Held while a recording is being made, in whichever tab. */
export function making(id: string): string {
  return `${DATABASE}:${id}`;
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

  /** The latest first. */
  async list(): Promise<Recording[]> {
    return (await this.everything()).filter((r) => !r.deleted).toSorted((a, b) => b.at - a.at);
  }

  /** Those deleted that the account doesn't know of included. */
  everything(): Promise<Recording[]> {
    return request(this.db.transaction(RECORDINGS).objectStore(RECORDINGS).getAll());
  }

  /** Changes what is known of a recording. Returns it as it now is, if it's still here. */
  async update(
    id: string,
    change: (recording: Recording) => Recording,
  ): Promise<Recording | undefined> {
    const stores = this.db.transaction(RECORDINGS, "readwrite");
    const store = stores.objectStore(RECORDINGS);
    const found: IDBRequest<Recording | undefined> = store.get(id);
    let changed: Recording | undefined;
    found.addEventListener("success", () => {
      if (!found.result || found.result.deleted) return;
      changed = change(found.result);
      store.put(changed);
    });
    await finished(stores);
    return changed;
  }

  /** Changes something for the account to know too. */
  revise(id: string, revision: Revision): Promise<Recording | undefined> {
    return this.update(id, (r) => {
      const revised = { ...r, changed: (r.changed ?? 0) + 1 };
      revise(revised, revision);
      return revised;
    });
  }

  /** Adds what follows on from the parts already there, and says what is now known of it. */
  keep(recording: Recording, from: number, parts: Blob[]): Promise<void> {
    const stores = this.db.transaction([RECORDINGS, PARTS], "readwrite");
    stores.objectStore(RECORDINGS).put(recording);
    parts.forEach((part, i) => stores.objectStore(PARTS).put(part, [recording.id, from + i]));
    return finished(stores);
  }

  get(id: string): Promise<Recording | undefined> {
    return request(this.db.transaction(RECORDINGS).objectStore(RECORDINGS).get(id));
  }

  addSound(id: string, sound: Blob): Promise<void> {
    const stores = this.db.transaction(PARTS, "readwrite");
    stores.objectStore(PARTS).put(sound, [id, 0]);
    return finished(stores);
  }

  /** The sound, if it's here. */
  async sound({ id, type }: Recording): Promise<Blob | undefined> {
    const parts: Blob[] = await request(
      this.db.transaction(PARTS).objectStore(PARTS).getAll(wholeOf(id)),
    );
    return parts.length > 0 ? new Blob(parts, { type }) : undefined;
  }

  /** Deletes a recording, leaving only what it takes to delete it from the account. */
  delete({ id, at, synced }: Recording): Promise<void> {
    const stores = this.db.transaction([RECORDINGS, PARTS], "readwrite");
    stores
      .objectStore(RECORDINGS)
      .put({ id, at, name: "", type: "", deleted: true, ...(synced && { synced }) });
    stores.objectStore(PARTS).delete(wholeOf(id));
    return finished(stores);
  }

  forget(id: string): Promise<void> {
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
  readonly recording: Recording;
  private readonly recorder: MediaRecorder;
  /** What has been recorded and not saved yet. */
  private waiting: Blob[] = [];
  private kept = 0;
  private saving: Promise<void> = Promise.resolve();
  private failing = false;
  private asked = false;
  private awake: WakeLockSentinel | undefined;
  private release: () => void = () => {};
  private readonly done = new Promise<void>((resolve) => (this.release = resolve));

  private constructor(
    private readonly recordings: Recordings,
    readonly microphone: MediaStream,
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
      // Some browsers only settle on one once they record.
      this.recording.type = this.recorder.mimeType || data.type;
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
    // spec: DIC#recordings-in-an-account
    // So that it isn't uploaded before it's finished.
    void navigator.locks.request(making(recorder.id), () => recorder.done);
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

  /** Takes note of something to keep with it. */
  describe(revision: Revision): void {
    revise(this.recording, revision);
    this.save();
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
    // It may have been told something meanwhile.
    for (let last; last !== this.saving;) {
      last = this.saving;
      // oxlint-disable-next-line no-await-in-loop -- as above
      await last;
    }
    this.release();
    this.telling.ended(this.recording, this.asked);
  }
}
