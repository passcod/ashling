import { unsynced, type Library } from "./library.js";
import type { Change, Live, Session } from "./session.js";
import { SignedOut, call, failure } from "./sync.js";

/** How long to gather changes for before passing them on, in milliseconds. */
const GATHER = 200;
/** The same when nobody else is there to follow. */
const ALONE = 5000;
/** How long to wait for whoever is writing to hand over, in milliseconds. */
const ANSWER = 8000;
/** How long a connection can be lost for before the document is anyone's to write in. */
const GRACE = 5000;
/** The most to pass on at once, in characters. Beyond that, uploading the document is better. */
const MOST = 1_000_000;

/** Where a tab keeps which one it is while it reloads. */
const TAB = "ashling-tab";

/** What the server says after being asked something about who is writing. */
interface Desked {
  writer: string | null;
  /** Up to which change it has what was written since the last upload. */
  end: number | null;
}

/** What is needed to get documents to and from the account. */
interface Uploads {
  readonly session: Session | undefined;
  signedIn(): string | undefined;
  queue(task: () => Promise<void>): void;
  one(id: string): Promise<void>;
}

// spec: SYN#writing
/** Sees to it that a document is written in one place at a time, and that others follow. */
export class Writing {
  readonly tab: string = sessionStorage.getItem(TAB) ?? crypto.randomUUID();
  /** Called when the open document can no longer be changed here, or can again. */
  onLocked: (locked: boolean) => void = () => {};

  private readonly writers = new Map<string, string>();
  private tabs = 1;
  private listening = false;
  /** The document being handed over to someone else. */
  private handing: string | undefined;
  /** Up to which change the server has what was written here, if it does. */
  private sent: number | undefined;
  private gathering: ReturnType<typeof setTimeout> | undefined;
  private losing: ReturnType<typeof setTimeout> | undefined;
  /** What is being asked of the server, one thing at a time. */
  private work: Promise<void> = Promise.resolve();

  constructor(
    private readonly library: Library,
    private readonly uploads: Uploads,
  ) {
    // Kept only between pages, as duplicating a tab copies what it keeps.
    sessionStorage.removeItem(TAB);
    addEventListener("pagehide", () => sessionStorage.setItem(TAB, this.tab));
    addEventListener("pageshow", ({ persisted }) => {
      if (persisted) sessionStorage.removeItem(TAB);
    });
  }

  listen(source: EventSource): void {
    const on = <T>(event: string, action: (news: T) => void) =>
      source.addEventListener(event, ({ data }: MessageEvent<string>) => action(JSON.parse(data)));
    on<{ tabs: number; writers: Record<string, string> }>("ready", ({ tabs, writers }) => {
      clearTimeout(this.losing);
      this.listening = true;
      this.tabs = tabs;
      const id = this.uploads.session?.id();
      const mine = id !== undefined && this.writers.get(id) === this.tab;
      this.writers.clear();
      for (const [document, writer] of Object.entries(writers)) {
        if (writer === this.tab && !(mine && document === id)) {
          // From before this page was loaded.
          this.queue(() => this.release(document));
        } else this.writers.set(document, writer);
      }
      this.sent = undefined;
      // The server forgets everything when it restarts.
      if (mine && !this.writers.has(id)) {
        this.writers.set(id, this.tab);
        this.soon(0);
      }
      this.look();
    });
    on<{ tabs: number }>("tabs", ({ tabs }) => {
      const more = tabs > this.tabs;
      this.tabs = tabs;
      if (more && this.mine()) this.soon(0);
    });
    on<{ id: string; writer: string | null }>("writer", ({ id, writer }) => {
      const waited = this.waits(id);
      if (writer === null) this.writers.delete(id);
      else this.writers.set(id, writer);
      if (waited && !this.waits(id)) this.upload(id);
      if (this.uploads.session?.id() === id) this.look();
    });
    on<{ id: string; by: string }>("asked", ({ id, by }) => this.handOver(id, by));
    on<{ id: string; from: number; changes: Change[] }>("written", ({ id, from, changes }) => {
      const { session } = this.uploads;
      const writer = this.writers.get(id);
      if (session?.id() !== id || !writer || writer === this.tab) return;
      if (!session.more(writer, from, changes)) this.catchUp();
    });
  }

  /** The connection was lost, perhaps only for a moment. */
  lost(): void {
    if (!this.listening) return;
    clearTimeout(this.losing);
    if (navigator.onLine) this.losing = setTimeout(() => this.free(), GRACE);
    else this.free();
  }

  /** Without a connection, any document can be written in. */
  free(): void {
    clearTimeout(this.losing);
    this.listening = false;
    this.look();
  }

  // spec: SYN#writing
  /** Whether changes to a document are to be kept here for now, as someone else is writing. */
  waits(id: string): boolean {
    const writer = this.writers.get(id);
    return writer !== undefined && writer !== this.tab && this.handing !== id;
  }

  /** Takes note of a document having been opened. */
  opened(): void {
    this.sent = undefined;
    this.look();
  }

  /** Lets others write in the open document, once what was written here is uploaded. */
  leave(): void {
    clearTimeout(this.gathering);
    this.gathering = undefined;
    const id = this.uploads.session?.id();
    if (id === undefined || !this.mine()) return;
    this.writers.delete(id);
    this.sent = undefined;
    this.uploads.queue(async () => {
      // It may have been opened again, or come back into view, and written in since.
      if (this.writers.get(id) !== this.tab) await this.release(id);
    });
  }

  /** Takes note of a change made here. */
  changed(): void {
    const { session } = this.uploads;
    if (!session) return;
    if (!this.uploads.signedIn()) {
      session.forget(session.changed());
      return;
    }
    if (!this.listening) return;
    const id = session.id();
    const first = !this.mine();
    if (first) {
      this.writers.set(id, this.tab);
      this.sent = undefined;
    }
    this.soon(first ? 0 : this.tabs > 1 ? GATHER : ALONE);
  }

  /** Takes note of the open document having been uploaded with its first `at` changes. */
  uploaded(id: string, at: number): void {
    const { session } = this.uploads;
    if (session?.id() !== id) return;
    session.forget(at);
    if (this.mine() && this.sent === undefined) this.soon(0);
  }

  /** Takes note of a version from the account having replaced the open document. */
  replaced(): void {
    this.sent = undefined;
  }

  /** What was written since the last upload of a document someone else is writing in. */
  async live(id: string): Promise<Live | undefined> {
    const writer = this.writers.get(id);
    if (!this.listening || writer === undefined || writer === this.tab) return undefined;
    const response = await call(`/${id}/live`);
    if (!response.ok) throw await failure(response);
    return ((await response.json()) as Live | null) ?? undefined;
  }

  /** Has whoever is writing in the open document hand over, or writes regardless. */
  async takeOver(): Promise<void> {
    const id = this.uploads.session?.id();
    if (id === undefined) return;
    const before = this.writers.get(id);
    const { writer } = await this.claim(id, "ask");
    if (writer === this.tab) return;
    await new Promise((resolve) => setTimeout(resolve, ANSWER));
    const now = this.writers.get(id);
    const open = this.uploads.session?.id() === id;
    if (open && this.listening && now !== undefined && now === before) {
      await this.claim(id, "force");
    }
  }

  private mine(): boolean {
    const id = this.uploads.session?.id();
    return id !== undefined && this.writers.get(id) === this.tab;
  }

  private elsewhere(): boolean {
    const writer = this.writers.get(this.uploads.session?.id() ?? "");
    return this.listening && writer !== undefined && writer !== this.tab;
  }

  /** Sees whether the open document can be changed here. */
  private look(): void {
    const { session } = this.uploads;
    if (!session) return;
    if (this.elsewhere()) {
      this.lock(session, true);
      this.catchUp();
    } else if (session.locked) {
      // What was written elsewhere comes first, or carrying on from here would be a conflict.
      if (!this.listening) this.lock(session, false);
      else {
        this.uploads.queue(async () => {
          if (!this.elsewhere()) this.lock(session, false);
        });
      }
    }
  }

  private lock(session: Session, locked: boolean): void {
    if (session.locked === locked) return;
    session.locked = locked;
    if (session === this.uploads.session) this.onLocked(locked);
  }

  /** Someone else takes over writing. */
  private handOver(id: string, to: string): void {
    const { session } = this.uploads;
    if (session?.id() !== id || !this.mine()) return;
    this.writers.set(id, to);
    this.lock(session, true);
    clearTimeout(this.gathering);
    this.gathering = undefined;
    this.uploads.queue(async () => {
      this.handing = id;
      try {
        await this.uploads.one(id);
        await this.release(id, to);
      } catch (error) {
        // Nothing was handed over, so whoever asked carries on without what is only here.
        if (this.writers.get(id) === to) this.writers.set(id, this.tab);
        this.look();
        throw error;
      } finally {
        this.handing = undefined;
      }
    });
  }

  private queue(task: () => Promise<void>): void {
    this.work = this.work.then(async () => {
      try {
        await task();
      } catch (error) {
        // Whatever is wrong, uploading deals with it.
        if (!(error instanceof SignedOut)) console.warn("Writing isn't passed on for now.", error);
      }
    });
  }

  private soon(wait: number): void {
    if (this.gathering !== undefined && wait > 0) return;
    clearTimeout(this.gathering);
    this.gathering = setTimeout(() => {
      this.gathering = undefined;
      this.queue(() => this.pass());
    }, wait);
  }

  /** Passes on what was written here. */
  private async pass(): Promise<void> {
    const { session } = this.uploads;
    if (!session || !this.listening || !this.mine()) return;
    const id = session.id();
    if (this.sent === undefined) {
      const { synced } = await this.library.about(id);
      const changes = synced && session.since(synced.at);
      const base = changes && { version: synced.version, at: synced.at, changes };
      const small = base && JSON.stringify(base).length < MOST;
      this.heard(id, await this.claim(id, "free", small ? base : undefined));
      // Those following need a version to start from.
      if (!small && this.mine() && this.tabs > 1) this.upload(id);
      return;
    }
    const from = this.sent;
    const changes = session.since(from);
    if (!changes) {
      this.sent = undefined;
      return this.pass();
    }
    if (changes.length === 0) return;
    if (JSON.stringify(changes).length > MOST) {
      this.sent = undefined;
      this.upload(id);
      return;
    }
    const answer = await this.ask(`/${id}/live`, { tab: this.tab, from, changes });
    this.heard(id, answer);
    // Uploading may have moved where the server counts from.
    if (this.mine() && (answer.end === null || answer.end < from + changes.length)) {
      this.sent = undefined;
      return this.pass();
    }
  }

  private heard(id: string, { writer, end }: Desked): void {
    if (this.uploads.session?.id() !== id) return;
    this.sent = writer === this.tab && end !== null ? end : undefined;
    if (writer !== null && writer !== this.tab && this.mine()) {
      this.writers.set(id, writer);
      this.look();
    }
  }

  private upload(id: string): void {
    this.uploads.queue(() => this.uploads.one(id));
  }

  private catchUp(): void {
    this.queue(async () => {
      const { session } = this.uploads;
      if (!session || !this.elsewhere()) return;
      const id = session.id();
      const [live, { entry, synced }] = await Promise.all([this.live(id), this.library.about(id)]);
      // If it's from another version, that version is on its way.
      if (!live || live.version !== synced?.version || !entry || unsynced(entry, synced)) return;
      if (this.uploads.session === session && this.elsewhere()) await session.follow(live);
    });
  }

  private claim(
    id: string,
    how: "free" | "ask" | "force",
    base?: { version: string; at: number; changes: Change[] },
  ): Promise<Desked> {
    return this.ask(`/${id}/writer`, { tab: this.tab, how, base });
  }

  private async release(id: string, to?: string): Promise<void> {
    await this.ask(`/${id}/writer/release`, { tab: this.tab, to });
  }

  private async ask(path: string, what: object): Promise<Desked> {
    const response = await call(path, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(what),
    });
    if (!response.ok) throw await failure(response);
    return (await response.json()) as Desked;
  }
}
