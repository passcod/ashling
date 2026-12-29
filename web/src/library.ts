import type { Op } from "./pkg/ashling_wasm.js";

const DATABASE = "ashling";
const DOCUMENTS = "documents";
/** Each document's whole state as of when its log was last emptied, by document. */
const SAVED = "saved";
/** Operations made since, by document and place in its log. */
const LOG = "operations";
/** What each document was like when it last matched the one in the account, by document. */
const SYNCED = "synced";

/** How long a deleted document is kept, in milliseconds. */
const KEPT = 30 * 24 * 60 * 60 * 1000;

/** What the list of documents shows of one, kept apart from its contents. */
export interface Entry {
  id: string;
  title: string;
  /** The first few words of the text. */
  opening: string;
  editedAt: number;
  deletedAt?: number;
  /** Goes up with every change. */
  changed?: number;
  /** Whether this is the version of a conflicting document that wasn't carried on with. */
  other?: boolean;
}

export interface Synced {
  account: string;
  /** The version in the account. */
  version: string;
  /** The entry's `changed` then. */
  at: number;
  /** Whether the author has yet to choose between this version and the account's. */
  conflict?: boolean;
  /** Whether the document was removed for good, here and there. */
  removed?: boolean;
}

/** Whether a document has changes the account doesn't. */
export function unsynced(entry: Entry, synced: Synced | undefined): boolean {
  return changes(entry) !== synced?.at;
}

export function changes(entry: Pick<Entry, "changed"> | undefined): number {
  return entry?.changed ?? 0;
}

export interface Stored {
  entry: Entry;
  /** The state the log follows on from, or none for a document that is all log. */
  saved: string | undefined;
  log: Op[];
  /** The place in the log after its last operation. */
  next: number;
}

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.addEventListener("success", () => resolve(req.result));
    req.addEventListener("error", () => reject(req.error));
  });
}

function finished(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.addEventListener("complete", () => resolve());
    transaction.addEventListener("abort", () => reject(transaction.error));
  });
}

function wholeLog(id: string): IDBKeyRange {
  return IDBKeyRange.bound([id], [id, []]);
}

/** Moves the one document the first versions kept into the collection. */
function adopt(stores: IDBTransaction, version: number, id: string): void {
  const log = stores.objectStore("log").getAll();
  const saved = version < 2 ? undefined : stores.objectStore("saved-1").get("document");
  (saved ?? log).addEventListener("success", () => {
    const ops = log.result as Op[];
    if (saved?.result !== undefined || ops.length > 0) {
      const entry: Entry = { id, title: "", opening: "", editedAt: Date.now() };
      stores.objectStore(DOCUMENTS).add(entry);
      if (saved?.result !== undefined) stores.objectStore(SAVED).add(saved.result, id);
      ops.forEach((op, i) => stores.objectStore(LOG).add(op, [id, i]));
    }
    stores.db.deleteObjectStore("log");
    if (version >= 2) stores.db.deleteObjectStore("saved-1");
  });
}

/** Every document kept in this browser. */
export class Library {
  private readonly channel = new BroadcastChannel(DATABASE);
  private readonly watchers = new Set<() => void>();

  private constructor(
    private readonly db: IDBDatabase,
    /** The document just moved in from an earlier version, whose opening words aren't known. */
    readonly adopted: string | undefined,
  ) {
    this.channel.addEventListener("message", () => this.tell());
  }

  /** Calls `waiting` if tabs running an older version have to be closed first. */
  static async open(waiting: () => void): Promise<Library> {
    const req = indexedDB.open(DATABASE, 4);
    req.addEventListener("blocked", waiting);
    let adopted: string | undefined;
    req.addEventListener("upgradeneeded", ({ oldVersion }) => {
      const stores = req.transaction!;
      req.result.createObjectStore(SYNCED);
      if (oldVersion === 3) return;
      if (oldVersion === 2) stores.objectStore(SAVED).name = "saved-1";
      req.result.createObjectStore(DOCUMENTS, { keyPath: "id" });
      req.result.createObjectStore(SAVED);
      req.result.createObjectStore(LOG);
      if (oldVersion > 0) {
        adopted = crypto.randomUUID();
        adopt(stores, oldVersion, adopted);
      }
    });
    const library = new Library(await request(req), adopted);
    // spec: DOC#working-offline
    void navigator.storage?.persist();
    await library.purge();
    return library;
  }

  /** Calls `changed` when another tab, or another device, changes the collection. */
  watch(changed: () => void): () => void {
    this.watchers.add(changed);
    return () => this.watchers.delete(changed);
  }

  /** Says that the collection changed, in every tab. */
  announce(): void {
    this.tell();
    // oxlint-disable-next-line unicorn/require-post-message-target-origin -- channels have no target origin
    this.channel.postMessage(null);
  }

  private tell(): void {
    for (const watcher of this.watchers) watcher();
  }

  // spec: DOC#documents
  /** Most recently edited first, deleted ones included. */
  async list(): Promise<Entry[]> {
    const entries: Entry[] = await request(
      this.db.transaction(DOCUMENTS).objectStore(DOCUMENTS).getAll(),
    );
    return entries.toSorted((a, b) => b.editedAt - a.editedAt);
  }

  /** A document that isn't deleted. */
  async load(id: string): Promise<Stored | undefined> {
    const stored = await this.loadAny(id);
    return stored?.entry.deletedAt === undefined ? stored : undefined;
  }

  async loadAny(id: string): Promise<Stored | undefined> {
    const stores = this.db.transaction([DOCUMENTS, SAVED, LOG]);
    const [entry, saved, log, keys] = await Promise.all([
      request<Entry | undefined>(stores.objectStore(DOCUMENTS).get(id)),
      request<string | undefined>(stores.objectStore(SAVED).get(id)),
      request<Op[]>(stores.objectStore(LOG).getAll(wholeLog(id))),
      request(stores.objectStore(LOG).getAllKeys(wholeLog(id))),
    ]);
    if (!entry) return undefined;
    const last = keys.at(-1) as [string, number] | undefined;
    return { entry, saved, log, next: last ? last[1] + 1 : 0 };
  }

  /** Adds a document, with its state when it isn't empty. */
  add(entry: Entry, saved?: string): Promise<void> {
    const stores = this.db.transaction([DOCUMENTS, SAVED], "readwrite");
    stores.objectStore(DOCUMENTS).add(entry);
    if (saved !== undefined) stores.objectStore(SAVED).add(saved, entry.id);
    return finished(stores);
  }

  async about(id: string): Promise<{ entry: Entry | undefined; synced: Synced | undefined }> {
    const stores = this.db.transaction([DOCUMENTS, SYNCED]);
    const [entry, synced] = await Promise.all([
      request<Entry | undefined>(stores.objectStore(DOCUMENTS).get(id)),
      request<Synced | undefined>(stores.objectStore(SYNCED).get(id)),
    ]);
    return { entry, synced };
  }

  async allSynced(): Promise<Map<string, Synced>> {
    const store = this.db.transaction(SYNCED).objectStore(SYNCED);
    const [ids, all] = await Promise.all([
      request(store.getAllKeys()),
      request<Synced[]>(store.getAll()),
    ]);
    return new Map(ids.map((id, i) => [id as string, all[i]!]));
  }

  setSynced(id: string, synced: Synced): Promise<void> {
    const stores = this.db.transaction(SYNCED, "readwrite");
    stores.objectStore(SYNCED).put(synced, id);
    return finished(stores);
  }

  // spec: SYN#fetching
  /**
   * Puts a version from the account in place of the one here, unless that has changed from what
   * it was `expected` to be. Returns whether it did.
   */
  async receive(
    entry: Entry,
    saved: string,
    synced: Synced,
    expected: number | undefined,
  ): Promise<boolean> {
    const stores = this.db.transaction([DOCUMENTS, SAVED, LOG, SYNCED], "readwrite");
    const documents = stores.objectStore(DOCUMENTS);
    const found: IDBRequest<Entry | undefined> = documents.get(entry.id);
    let received = false;
    found.addEventListener("success", () => {
      if ((found.result && changes(found.result)) !== expected) return;
      documents.put(entry);
      stores.objectStore(SAVED).put(saved, entry.id);
      stores.objectStore(LOG).delete(wholeLog(entry.id));
      stores.objectStore(SYNCED).put(synced, entry.id);
      received = true;
    });
    await finished(stores);
    return received;
  }

  describe(entry: Entry): Promise<void> {
    const stores = this.db.transaction(DOCUMENTS, "readwrite");
    stores.objectStore(DOCUMENTS).put(entry);
    return finished(stores);
  }

  append(entry: Entry, at: number, ops: Op[]): Promise<void> {
    const stores = this.db.transaction([DOCUMENTS, LOG], "readwrite");
    stores.objectStore(DOCUMENTS).put(entry);
    ops.forEach((op, i) => stores.objectStore(LOG).add(op, [entry.id, at + i]));
    return finished(stores);
  }

  // spec: DOC#keeping-the-document
  /**
   * Replaces a document's log with its state, which must hold everything in the log. Both happen,
   * or neither does, and after any writes to the log already under way.
   */
  fold(entry: Entry, saved: string): Promise<void> {
    const stores = this.db.transaction([DOCUMENTS, SAVED, LOG], "readwrite");
    stores.objectStore(DOCUMENTS).put(entry);
    stores.objectStore(SAVED).put(saved, entry.id);
    stores.objectStore(LOG).delete(wholeLog(entry.id));
    return finished(stores);
  }

  // spec: DOC#deleting
  /** Marks a document deleted. Returns false if it's open in another tab. */
  async delete(id: string): Promise<boolean> {
    const deleted = await whileClosed(id, async () => {
      await this.setDeleted(id, Date.now());
      return true;
    });
    return deleted ?? false;
  }

  restore(id: string): Promise<void> {
    return this.setDeleted(id, undefined);
  }

  private setDeleted(id: string, deletedAt: number | undefined): Promise<void> {
    const stores = this.db.transaction(DOCUMENTS, "readwrite");
    const documents = stores.objectStore(DOCUMENTS);
    const found: IDBRequest<Entry | undefined> = documents.get(id);
    found.addEventListener("success", () => {
      if (found.result) {
        const { deletedAt: _, ...entry } = found.result;
        const changed = changes(entry) + 1;
        documents.put(
          deletedAt === undefined ? { ...entry, changed } : { ...entry, changed, deletedAt },
        );
      }
    });
    return finished(stores);
  }

  /** Removes for good what was deleted long enough ago. */
  private async purge(): Promise<void> {
    const old = (await this.list()).filter((e) => (e.deletedAt ?? Infinity) < Date.now() - KEPT);
    if (old.length > 0) await this.remove(old.map((e) => e.id));
  }

  /** Leaves what is known of the account's versions, so that they get removed too. */
  async remove(ids: string[]): Promise<void> {
    const stores = this.db.transaction([DOCUMENTS, SAVED, LOG], "readwrite");
    for (const id of ids) {
      stores.objectStore(DOCUMENTS).delete(id);
      stores.objectStore(SAVED).delete(id);
      stores.objectStore(LOG).delete(wholeLog(id));
    }
    await finished(stores);
  }
}

/** Does something to a document that no tab has open. Returns nothing if one has. */
export function whileClosed<T>(id: string, action: () => Promise<T>): Promise<T | undefined> {
  return navigator.locks.request(lockName(id), { ifAvailable: true }, async (lock) =>
    lock ? action() : undefined,
  );
}

function lockName(id: string): string {
  return `${DATABASE}:${id}`;
}

// spec: DOC#keeping-the-document
/**
 * Waits for this to be the only tab with the document open, and keeps it so until what this
 * returns is called. Calls `waiting` if another has it.
 */
export function onlyTab(id: string, waiting: () => void, signal: AbortSignal): Promise<() => void> {
  return new Promise((resolve, reject) => {
    // A page being reloaded can take a moment to let go.
    const slow = setTimeout(waiting, 300);
    const held = () =>
      new Promise<void>((release) => {
        clearTimeout(slow);
        resolve(() => release());
      });
    navigator.locks.request(lockName(id), { signal }, held).catch((error: unknown) => {
      clearTimeout(slow);
      reject(error);
    });
  });
}
