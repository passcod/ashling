import { Editor, type Op, type View } from "./pkg/ashling_wasm.js";
import { onlyTab, type Entry, type Library, type Stored } from "./library.js";

/** Once this many operations are logged, they're folded into the document's saved state. */
const FOLD_AFTER = 500;
/** How long without a change to wait before doing so, in milliseconds, to keep typing smooth. */
const PAUSE = 1500;
/** How long to wait before trying again to save what couldn't be, in milliseconds. */
const RETRY = 5000;

const OPENING_WORDS = 8;
const OPENING_LENGTH = 80;

/** What marks a file as holding a document. */
const FORMAT = "ashling";

// spec: DOC#documents
function openingOf(text: string): string {
  const words = text.slice(0, 1000).split(/\s+/).filter(Boolean);
  return words.slice(0, OPENING_WORDS).join(" ").slice(0, OPENING_LENGTH);
}

function newEntry(title: string, opening: string): Entry {
  return { id: crypto.randomUUID(), title, opening, editedAt: Date.now() };
}

/** Adds an empty document. Returns its identifier. */
export async function addEmpty(library: Library): Promise<string> {
  const entry = newEntry("", "");
  await library.add(entry);
  return entry.id;
}

function toFile(title: string, state: string): string {
  return `{"format":${JSON.stringify(FORMAT)},"title":${JSON.stringify(title)},${state.slice(1)}`;
}

function editorOf({ saved, log }: Stored): Editor {
  return saved === undefined ? Editor.load(log) : Editor.restore(saved, log);
}

// spec: SAV#file
/** A document's file, without opening it for editing. */
export async function fileOf(library: Library, id: string): Promise<string> {
  const stored = await library.load(id);
  if (!stored) throw new Error("That document no longer exists.");
  const editor = editorOf(stored);
  try {
    return toFile(stored.entry.title, editor.save());
  } finally {
    editor.free();
  }
}

// spec: DOC#document-files
/** Adds the document in a file. Returns its identifier. */
export async function addFile(library: Library, file: string): Promise<string> {
  let about: unknown;
  try {
    about = JSON.parse(file);
  } catch {
    about = undefined;
  }
  const known = about as { format?: unknown; title?: unknown } | null | undefined;
  if (known?.format !== FORMAT || typeof known.title !== "string") {
    throw new Error("That isn't an Ashling document.");
  }
  let editor: Editor;
  try {
    editor = Editor.restore(file, []);
  } catch (error) {
    const why = error instanceof Error ? error.message : String(error);
    throw new Error(`That file can't be loaded: ${why}.`, { cause: error });
  }
  try {
    const entry = newEntry(known.title, openingOf(editor.view().text));
    await library.add(entry, editor.save());
    return entry.id;
  } finally {
    editor.free();
  }
}

/** Fills in the opening words of the document moved in from an earlier version, if any. */
export async function describeAdopted(library: Library): Promise<void> {
  const stored = library.adopted && (await library.load(library.adopted));
  if (!stored) return;
  const editor = editorOf(stored);
  try {
    await library.describe({ ...stored.entry, opening: openingOf(editor.view().text) });
  } finally {
    editor.free();
  }
}

/** An open document: the core's editor, with what it does kept in the library. */
export class Session {
  /** Called when changes stop, or start again, being saved. */
  onSaving: (saving: boolean) => void = () => {};

  private timer: ReturnType<typeof setTimeout> | undefined;
  private current: View;
  private failing = false;

  private constructor(
    private readonly library: Library,
    private readonly editor: Editor,
    private entry: Entry,
    private logged: number,
    private next: number,
    private readonly release: () => void,
  ) {
    this.current = editor.view();
    this.foldSoon();
  }

  /**
   * Opens a document, or returns nothing if there is no such document. Calls `waiting` if another
   * tab has it open, and opens it after that.
   */
  static async open(
    library: Library,
    id: string,
    waiting: () => void,
    signal: AbortSignal,
  ): Promise<Session | undefined> {
    const release = await onlyTab(id, waiting, signal);
    try {
      const stored = await library.load(id);
      if (stored) {
        const { entry, log, next } = stored;
        return new Session(library, editorOf(stored), entry, log.length, next, release);
      }
    } catch (error) {
      release();
      throw error;
    }
    release();
    return undefined;
  }

  // spec: DOC#keeping-the-document
  close(): void {
    // What isn't saved yet can't wait for a pause that won't come.
    if (this.failing) this.fold();
    clearTimeout(this.timer);
    this.onSaving = () => {};
    // A document nothing was ever put in isn't worth a place in the list.
    if (this.next === 0 && this.entry.title === "" && this.current.layers.length === 0) {
      void this.library.remove([this.entry.id]);
    }
    this.release();
    this.editor.free();
  }

  view(): View {
    return this.current;
  }

  title(): string {
    return this.entry.title;
  }

  opening(): string {
    return this.entry.opening;
  }

  rename(title: string): void {
    this.entry = { ...this.entry, title: title.trim() };
    this.keep(this.library.describe(this.entry));
  }

  /** Runs an action on the editor and saves what it did. Returns the refusal, if refused. */
  run(action: (editor: Editor) => Op[]): string | undefined {
    let ops: Op[];
    try {
      ops = action(this.editor);
    } catch (error) {
      if (typeof error === "string") return error;
      throw error;
    }
    if (ops.length === 0) return undefined;
    this.current = this.editor.view();
    // A preview shows other text than the document's own.
    const opening = this.current.editable ? openingOf(this.current.text) : this.entry.opening;
    this.entry = { ...this.entry, opening, editedAt: Date.now() };
    // After a failure the log has a gap, so nothing more can go in it until it's folded.
    if (!this.failing) this.keep(this.library.append(this.entry, this.next, ops));
    this.next += ops.length;
    this.logged += ops.length;
    this.foldSoon();
    return undefined;
  }

  export(): string | undefined {
    try {
      return this.editor.export();
    } catch {
      return undefined;
    }
  }

  file(): string {
    return toFile(this.entry.title, this.editor.save());
  }

  // spec: DOC#keeping-the-document
  private keep(write: Promise<void>): void {
    write.catch((error: unknown) => {
      console.error("A change couldn't be saved.", error);
      this.failing = true;
      this.onSaving(false);
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.fold(), RETRY);
    });
  }

  private foldSoon(): void {
    if (this.failing) return;
    clearTimeout(this.timer);
    if (this.logged >= FOLD_AFTER) this.timer = setTimeout(() => this.fold(), PAUSE);
  }

  private fold(): void {
    let state: string;
    try {
      state = this.editor.save();
    } catch (error) {
      console.error("Keeping the document's log, as its state couldn't be saved.", error);
      return;
    }
    this.logged = 0;
    const upTo = this.next;
    const saved = this.library.fold(this.entry, state).then(() => {
      if (!this.failing) return;
      // Changes made meanwhile are in neither the state nor the log.
      if (this.next !== upTo) return this.fold();
      this.failing = false;
      this.onSaving(true);
    });
    this.keep(saved);
  }
}
