import { changes, unsynced, whileClosed, type Entry, type Library } from "./library.js";
import { REMOVED, packed, unpacked, type Session } from "./session.js";
import { keepDefaults, standing, type Standing } from "./account.js";
import { receive, untold, watchDefaults } from "./style.js";
import { RecordingSync } from "./recording-sync.js";
import { Writing } from "./writing.js";

const DOCUMENTS = "../api/documents";
/** Remembers which account this browser is signed in to while the server can't be asked. */
const ACCOUNT = "ashling-account";
/** How long without a change to wait before uploading, in milliseconds. */
const PAUSE = 5000;
/** How often a document being written can be uploaded in the long run, in milliseconds. */
const SPACING = 60_000;
/** How many uploads can come sooner than that, after a while without any. */
const BURST = 5;
/** How long to wait before trying again what couldn't be done, in milliseconds. */
const RETRY = 30_000;

interface Theirs {
  text: string;
  version: string;
}

export class SignedOut extends Error {}

async function compress(text: string): Promise<Blob> {
  const stream = new Blob([text]).stream().pipeThrough(new CompressionStream("gzip"));
  return new Response(stream).blob();
}

export async function call(path: string, init: RequestInit = {}): Promise<Response> {
  const response = await fetch(DOCUMENTS + path, init);
  if (response.status === 401) throw new SignedOut();
  return response;
}

export async function failure(response: Response): Promise<Error> {
  return new Error((await response.text()) || `The server answered with ${response.status}.`);
}

/** Keeps the documents in this browser and those in the author's account the same. */
export class Sync {
  /** The document open in this tab. */
  session: Session | undefined;
  /** Who is writing in it. */
  readonly writing: Writing;
  readonly recordings = new RecordingSync(() => this.account);
  /** Called when the open document was deleted on another device. */
  onGone: () => void = () => {};

  private account: string | undefined = localStorage.getItem(ACCOUNT) ?? undefined;
  /** Whether the server ended a session the author hadn't signed out of. */
  private ended = false;
  private telling = false;
  private source: EventSource | undefined;
  /** The versions in the account, as last heard. */
  private readonly theirs = new Map<string, string>();
  /** When each document will have been uploaded no more often than it should be. */
  private readonly paid = new Map<string, number>();
  private pending: { since: number; timer: ReturnType<typeof setTimeout> } | undefined;
  private retry: ReturnType<typeof setTimeout> | undefined;
  /** What is being done now, and what is to be done after it, one thing at a time. */
  private work: Promise<void> = Promise.resolve();

  constructor(private readonly library: Library) {
    this.writing = new Writing(library, this);
    watchDefaults(() => {
      if (this.source && untold()) void this.defaults();
    });
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) {
        this.push();
        this.writing.leave();
        this.disconnect();
      } else {
        this.connect();
      }
    });
    addEventListener("online", () => {
      this.recordings.soon();
      if (this.source) this.queue(() => this.all());
      else this.connect();
    });
  }

  async start(): Promise<void> {
    if (this.account) this.connect();
    else this.stands(await standing());
  }

  signedIn(): string | undefined {
    return this.account;
  }

  /** Whether the author has to sign in again for documents to be uploaded. */
  lapsed(): boolean {
    return this.ended;
  }

  /** Takes note of whether the author is signed in. */
  stands(now: Standing): void {
    if (typeof now !== "string") {
      if (now.id !== this.account) this.disconnect();
      this.account = now.id;
      this.ended = false;
      localStorage.setItem(ACCOUNT, now.id);
      this.connect();
    } else if (now === "signed out" && this.account) {
      this.forget();
    }
  }

  // spec: FMT#document-style
  /** Makes the author's defaults the same here and in the account. */
  private async defaults(): Promise<void> {
    // Once at a time, or an older answer could come last.
    if (this.telling) return;
    this.telling = true;
    try {
      const told = untold();
      const now = told ? await keepDefaults(told) : await standing();
      if (typeof now !== "string" && now.id === this.account) receive(now.style, told);
    } catch (error) {
      // It's tried again on connecting next.
      console.warn("The defaults couldn't be kept in the account.", error);
      return;
    } finally {
      this.telling = false;
    }
    if (untold()) void this.defaults();
  }

  private forget(): void {
    this.disconnect();
    this.account = undefined;
    localStorage.removeItem(ACCOUNT);
    this.library.announce();
  }

  // spec: SYN#fetching
  private connect(): void {
    if (!this.account || this.source || document.hidden) return;
    clearTimeout(this.retry);
    const source = new EventSource(`${DOCUMENTS}/changes?tab=${this.writing.tab}`);
    this.source = source;
    // Once it's listening, so that nothing changes unnoticed between the list and then.
    source.addEventListener("ready", () => {
      this.queue(() => this.all());
      this.recordings.soon();
      void this.defaults();
    });
    this.writing.listen(source);
    source.addEventListener("message", ({ data }: MessageEvent<string>) => {
      const { id, version } = JSON.parse(data) as { id: string; version: string };
      this.queue(async () => {
        this.theirs.set(id, version);
        await this.one(id);
      });
    });
    source.addEventListener("error", () => {
      this.writing.lost();
      // Otherwise the browser is already trying again.
      if (source.readyState !== EventSource.CLOSED || this.source !== source) return;
      this.source = undefined;
      // The reason isn't given here, but asking for anything else gives it.
      this.queue(() => this.all());
      this.later();
    });
  }

  private disconnect(): void {
    clearTimeout(this.retry);
    this.source?.close();
    this.source = undefined;
    this.writing.free();
  }

  private later(): void {
    clearTimeout(this.retry);
    this.retry = setTimeout(() => {
      if (this.source) this.queue(() => this.all());
      else this.connect();
    }, RETRY);
  }

  /** Runs a task after everything that is to be done already. */
  queue(task: () => Promise<void>): void {
    this.work = this.work.then(async () => {
      try {
        if (this.account) await task();
      } catch (error) {
        if (error instanceof SignedOut) {
          this.ended = true;
          this.forget();
        } else {
          console.warn("Documents couldn't be synced for now.", error);
          this.later();
        }
      }
    });
  }

  // spec: SYN#uploading
  /** Uploads the open document once the author pauses, or has gone on for long enough. */
  soon(): void {
    const id = this.session?.id();
    if (!id || !this.account) return;
    const now = Date.now();
    const since = this.pending?.since ?? now;
    const allowed = (this.paid.get(id) ?? 0) - (BURST - 1) * SPACING;
    // Someone who never pauses still gets their work uploaded.
    const at = Math.max(Math.min(now + PAUSE, since + SPACING), allowed);
    clearTimeout(this.pending?.timer);
    const timer = setTimeout(() => {
      this.pending = undefined;
      this.queue(() => this.one(id));
    }, at - now);
    this.pending = { since, timer };
  }

  /** Uploads everything that isn't yet. */
  push(): void {
    clearTimeout(this.pending?.timer);
    this.pending = undefined;
    this.queue(async () => {
      const [entries, synced] = await Promise.all([this.library.list(), this.library.allSynced()]);
      const here = new Set(entries.map((entry) => entry.id));
      const removed = [...synced].filter(([id, known]) => !here.has(id) && !known.removed);
      const changed = entries.filter((entry) => unsynced(entry, synced.get(entry.id)));
      await this.each([...changed.map((entry) => entry.id), ...removed.map(([id]) => id)]);
    });
  }

  private async all(): Promise<void> {
    const response = await call("");
    if (!response.ok) throw await failure(response);
    const { account, documents } = (await response.json()) as {
      account: string;
      documents: Record<string, string>;
    };
    // Another tab may have signed in to another account.
    this.account = account;
    this.theirs.clear();
    for (const [id, version] of Object.entries(documents)) this.theirs.set(id, version);
    const [entries, synced] = await Promise.all([this.library.list(), this.library.allSynced()]);
    await this.each(
      new Set([...entries.map((e) => e.id), ...synced.keys(), ...this.theirs.keys()]),
    );
  }

  /** One document that can't be synced doesn't stop the others. */
  private async each(ids: Iterable<string>): Promise<void> {
    let trouble: unknown;
    for (const id of ids) {
      try {
        await this.one(id);
      } catch (error) {
        if (error instanceof SignedOut) throw error;
        trouble = error;
      }
    }
    if (trouble) throw trouble;
  }

  /** Uploads or fetches a document, whichever it needs. */
  one(id: string): Promise<void> {
    // Another tab may be at it too.
    return navigator.locks.request(`${ACCOUNT}:${id}`, () => this.settle(id));
  }

  /** Makes a document the same here and in the account, if that takes no choice. */
  private async settle(id: string): Promise<void> {
    const account = this.account!;
    const { entry, synced } = await this.library.about(id);
    // spec: SYN#documents-in-an-account
    if (synced && synced.account !== account) return;
    const version = this.theirs.get(id);
    const changed = entry ? unsynced(entry, synced) : synced !== undefined && !synced.removed;
    if (version === undefined || version === synced?.version) {
      if (this.writing.waits(id)) return;
      if (changed || (entry && version === undefined)) await this.upload(id, version);
      return;
    }

    const theirs = await this.fetch(id);
    if (!theirs) return this.settle(id);
    const read = unpacked(id, theirs.text);
    const known = { account, version: theirs.version };
    if (!read) {
      if (entry && changed) return this.upload(id, theirs.version);
      if (entry) await this.remove(id, changes(entry));
      await this.library.setSynced(id, { ...known, at: changes(entry), removed: true });
      this.library.announce();
      return;
    }
    if (!entry || !changed) return this.receive(id, theirs);

    // spec: SYN#conflicts
    const stored = await this.library.loadAny(id);
    if (stored && packed(stored) === theirs.text) {
      await this.library.setSynced(id, { ...known, at: changes(stored.entry) });
      this.library.announce();
    } else if (entry.deletedAt !== undefined || read.entry.deletedAt !== undefined) {
      await this.carryOn(id, entry.deletedAt === undefined, theirs);
    } else if (!synced?.conflict) {
      const before = synced ?? { account, version: "", at: -1 };
      await this.library.setSynced(id, { ...before, conflict: true });
      this.library.announce();
    }
  }

  // spec: SYN#conflicts
  /** Carries on with one version of a document that changed in two places. */
  async choose(id: string, ours: boolean): Promise<void> {
    if (this.session?.id() === id && !this.session.saved()) {
      throw new Error("Your latest changes have to be saved first.");
    }
    await navigator.locks.request(`${ACCOUNT}:${id}`, async () => {
      const theirs = await this.fetch(id);
      if (theirs) await this.carryOn(id, ours, theirs);
    });
  }

  private async carryOn(id: string, ours: boolean, theirs: Theirs): Promise<void> {
    const stored = await this.library.loadAny(id);
    if (!stored) return;
    const other = unpacked(crypto.randomUUID(), ours ? theirs.text : packed(stored));
    if (other) await this.library.add({ ...other.entry, other: true }, other.saved);
    if (ours) await this.upload(id, theirs.version);
    else await this.receive(id, theirs);
    this.push();
  }

  private async fetch(id: string): Promise<Theirs | undefined> {
    const response = await call(`/${id}`);
    if (response.status === 404) {
      this.theirs.delete(id);
      return undefined;
    }
    if (!response.ok) throw await failure(response);
    const version = response.headers.get("etag") ?? "";
    this.theirs.set(id, version);
    return { text: await response.text(), version };
  }

  private async upload(id: string, replaces: string | undefined): Promise<void> {
    const stored = await this.library.loadAny(id);
    const empty = stored && stored.saved === undefined && stored.log.length === 0;
    if (empty && stored.entry.title === "" && replaces === undefined) return;
    const response = await call(`/${id}`, {
      method: "PUT",
      headers: {
        ...(replaces === undefined ? { "if-none-match": "*" } : { "if-match": replaces }),
        "x-ashling-tab": this.writing.tab,
        "x-ashling-at": String(changes(stored?.entry)),
      },
      body: await compress(stored ? packed(stored) : REMOVED),
    });
    this.paid.set(id, Math.max(this.paid.get(id) ?? 0, Date.now()) + SPACING);
    if (response.status === 412) {
      await this.fetch(id);
      return this.settle(id);
    }
    if (!response.ok) throw await failure(response);
    const { version } = (await response.json()) as { version: string };
    this.theirs.set(id, version);
    const known = { account: this.account!, version, at: changes(stored?.entry) };
    await this.library.setSynced(id, stored ? known : { ...known, removed: true });
    this.library.announce();
    this.writing.uploaded(id, known.at);
  }

  // spec: SYN#fetching
  private async receive(id: string, theirs: Theirs): Promise<void> {
    const read = unpacked(id, theirs.text);
    if (!read) return;
    const { entry: before } = await this.library.about(id);
    const at = changes(before) + 1;
    const entry: Entry = { ...read.entry, changed: at };
    const known = { account: this.account!, version: theirs.version, at };
    if (this.session?.id() === id) {
      const live = await this.writing.live(id);
      const since = live?.version === theirs.version ? live : undefined;
      if (this.session?.id() !== id) return this.receive(id, theirs);
      if (!this.session.replace(entry, read.saved, known, changes(before), since)) return;
      this.writing.replaced();
      if (entry.deletedAt !== undefined) this.onGone();
    } else {
      const expected = before && changes(before);
      await whileClosed(id, () => this.library.receive(entry, read.saved, known, expected));
    }
    this.library.announce();
  }

  private async remove(id: string, expected: number): Promise<void> {
    if (this.session?.id() === id) this.onGone();
    await whileClosed(id, async () => {
      const { entry } = await this.library.about(id);
      if (changes(entry) === expected) await this.library.remove([id]);
    });
  }
}
