import init, { Editor, type Op, type View } from "./pkg/ashling_wasm.js";

const DATABASE = "ashling";
const LOG = "log";

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.addEventListener("success", () => resolve(req.result));
    req.addEventListener("error", () => reject(req.error));
  });
}

function openDatabase(): Promise<IDBDatabase> {
  const req = indexedDB.open(DATABASE, 1);
  req.addEventListener("upgradeneeded", () => {
    req.result.createObjectStore(LOG, { autoIncrement: true });
  });
  return request(req);
}

/** The document: the core's editor, with its operation log kept in IndexedDB. */
export class Session {
  private constructor(
    private editor: Editor,
    private readonly db: IDBDatabase,
  ) {}

  static async open(): Promise<Session> {
    await init();
    const db = await openDatabase();
    // spec: DOC#working-offline
    void navigator.storage?.persist();
    const log: Op[] = await request(db.transaction(LOG).objectStore(LOG).getAll());
    const editor = log.length > 0 ? Editor.load(log) : new Editor();
    return new Session(editor, db);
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
    await request(this.db.transaction(LOG, "readwrite").objectStore(LOG).clear());
    this.editor.free();
    this.editor = new Editor();
  }

  private append(ops: Op[]): void {
    if (ops.length === 0) return;
    const store = this.db.transaction(LOG, "readwrite").objectStore(LOG);
    for (const op of ops) store.add(op);
  }
}
