import init, { Editor, type Op, type View } from "./pkg/ashling_wasm.js";

const DATABASE = "ashling";
/** Operations made since the state in SAVED, or since the beginning when there is none. */
const LOG = "log";
/** The document's whole state as of when LOG was last emptied, under one key. */
const SAVED = "saved";
const KEY = "document";

/** Once this many operations are logged, they're folded into the saved state. */
const FOLD_AFTER = 500;
/** How long without a change to wait before doing so, in milliseconds, to keep typing smooth. */
const PAUSE = 1500;

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.addEventListener("success", () => resolve(req.result));
    req.addEventListener("error", () => reject(req.error));
  });
}

function openDatabase(waiting: () => void): Promise<IDBDatabase> {
  const req = indexedDB.open(DATABASE, 2);
  req.addEventListener("blocked", waiting);
  req.addEventListener("upgradeneeded", (event) => {
    if (event.oldVersion < 1) req.result.createObjectStore(LOG, { autoIncrement: true });
    if (event.oldVersion < 2) req.result.createObjectStore(SAVED);
  });
  return request(req);
}

// spec: DOC#keeping-the-document
/** Waits for this tab to be the only one with the document open, and keeps it so. */
function onlyTab(waiting: () => void): Promise<void> {
  return new Promise((resolve) => {
    // A page being reloaded can take a moment to let go.
    const slow = setTimeout(waiting, 300);
    void navigator.locks.request(DATABASE, () => {
      clearTimeout(slow);
      resolve();
      // Held until the tab goes away.
      return new Promise(() => {});
    });
  });
}

/** The document: the core's editor, with its state and operation log kept in IndexedDB. */
export class Session {
  private timer: ReturnType<typeof setTimeout> | undefined;

  private constructor(
    private editor: Editor,
    private readonly db: IDBDatabase,
    private logged: number,
  ) {
    this.foldSoon();
  }

  /** Opens the document. Calls `waiting` if another tab has it open, and opens it after that. */
  static async open(waiting: () => void): Promise<Session> {
    await Promise.all([init(), onlyTab(waiting)]);
    const db = await openDatabase(waiting);
    // spec: DOC#working-offline
    void navigator.storage?.persist();
    const stores = db.transaction([LOG, SAVED]);
    const [log, saved] = await Promise.all([
      request<Op[]>(stores.objectStore(LOG).getAll()),
      request<string | undefined>(stores.objectStore(SAVED).get(KEY)),
    ]);
    const editor = saved === undefined ? Editor.load(log) : Editor.restore(saved, log);
    return new Session(editor, db, log.length);
  }

  view(): View {
    return this.editor.view();
  }

  /** Runs an action on the editor and saves what it did. Returns the refusal, if refused. */
  run(action: (editor: Editor) => Op[]): string | undefined {
    try {
      this.append(action(this.editor));
      return undefined;
    } catch (error) {
      if (typeof error === "string") return error;
      throw error;
    }
  }

  export(): string | undefined {
    try {
      return this.editor.export();
    } catch {
      return undefined;
    }
  }

  async clear(): Promise<void> {
    clearTimeout(this.timer);
    const stores = this.db.transaction([LOG, SAVED], "readwrite");
    await Promise.all([
      request(stores.objectStore(LOG).clear()),
      request(stores.objectStore(SAVED).clear()),
    ]);
    this.logged = 0;
    this.editor.free();
    this.editor = new Editor();
  }

  private append(ops: Op[]): void {
    if (ops.length === 0) return;
    const store = this.db.transaction(LOG, "readwrite").objectStore(LOG);
    for (const op of ops) store.add(op);
    this.logged += ops.length;
    this.foldSoon();
  }

  private foldSoon(): void {
    clearTimeout(this.timer);
    if (this.logged >= FOLD_AFTER) this.timer = setTimeout(() => this.fold(), PAUSE);
  }

  // spec: DOC#keeping-the-document
  /** Replaces the log with the document's state, which `save` has checked restores it. */
  private fold(): void {
    let state: string;
    try {
      state = this.editor.save();
    } catch (error) {
      console.error("Keeping the document's log, as its state couldn't be saved.", error);
      return;
    }
    // Every operation in the log is in the state: earlier writes to the log finish first, and no
    // other tab writes to it. Both changes happen, or neither does.
    const stores = this.db.transaction([LOG, SAVED], "readwrite");
    stores.objectStore(SAVED).put(state, KEY);
    stores.objectStore(LOG).clear();
    this.logged = 0;
  }
}
