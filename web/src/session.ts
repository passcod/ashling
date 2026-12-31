import {
  type Classified,
  Editor,
  type LayerId,
  type Op,
  type Setting,
  type Span,
  type Styled,
  type View,
} from "./pkg/ashling_wasm.js";
import { SCENE_BREAK } from "./format.js";
import { changes, onlyTab, type Entry, type Library, type Stored, type Synced } from "./library.js";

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
  const words = text
    .slice(0, 1000)
    .split(/\s+/)
    .filter((word) => word && word !== SCENE_BREAK);
  return words.slice(0, OPENING_WORDS).join(" ").slice(0, OPENING_LENGTH);
}

function newEntry(title: string, opening: string): Entry {
  return { id: crypto.randomUUID(), title, opening, editedAt: Date.now() };
}

/** What a document file or an account says about the document in it. */
interface About {
  format?: unknown;
  title?: unknown;
  edited?: unknown;
  deleted?: unknown;
  other?: unknown;
  removed?: unknown;
}

function aboutFile(file: string): About {
  let about: unknown;
  try {
    about = JSON.parse(file);
  } catch {
    about = undefined;
  }
  const known = about as About | null | undefined;
  if (known?.format !== FORMAT) throw new Error("That isn't an Ashling document.");
  return known;
}

// spec: SYN#stored-form
/** What the account keeps of a document. */
export function packed(stored: Stored): string {
  const { title, editedAt, deletedAt, other } = stored.entry;
  const editor = editorOf(stored);
  try {
    const about = JSON.stringify({
      format: FORMAT,
      title,
      edited: editedAt,
      deleted: deletedAt,
      other: other || undefined,
    });
    return `${about.slice(0, -1)},${editor.save().slice(1)}`;
  } finally {
    editor.free();
  }
}

/** What the account keeps in place of a document removed for good. */
export const REMOVED = JSON.stringify({ format: FORMAT, removed: true });

/** Reads what the account keeps of a document. Returns nothing if it was removed for good. */
export function unpacked(id: string, file: string): { entry: Entry; saved: string } | undefined {
  const { title, edited, deleted, other, removed } = aboutFile(file);
  if (removed === true) return undefined;
  const editor = Editor.restore(file, []);
  try {
    const entry: Entry = {
      id,
      title: typeof title === "string" ? title : "",
      opening: openingOf(editor.view().text),
      editedAt: typeof edited === "number" ? edited : Date.now(),
    };
    if (typeof deleted === "number") entry.deletedAt = deleted;
    if (other === true) entry.other = true;
    return { entry, saved: editor.save() };
  } finally {
    editor.free();
  }
}

/** Something the author did, as it's passed on to those following. */
export interface Change {
  ops?: Op[];
  title?: string;
  edited?: number;
}

/** What was changed after a version in the account, counting changes as the writer does. */
export interface Live {
  writer: string;
  version: string;
  at: number;
  changes: Change[];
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
  const { title } = aboutFile(file);
  if (typeof title !== "string") throw new Error("That isn't an Ashling document.");
  let editor: Editor;
  try {
    editor = Editor.restore(file, []);
  } catch (error) {
    const why = error instanceof Error ? error.message : String(error);
    throw new Error(`That file can't be loaded: ${why}.`, { cause: error });
  }
  try {
    const entry = newEntry(title, openingOf(editor.view().text));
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
  /** Called when the author changes something. */
  onChange: () => void = () => {};
  /** Called when a version from the account replaces what was open. */
  onReplaced: () => void = () => {};

  /** Whether the document is being written somewhere else, and so can't be changed here. */
  locked = false;
  /** Whether it's worth keeping even with nothing in it. */
  wanted = false;

  /** What changed here after the first `at` changes. */
  private recent: { at: number; changes: Change[] };
  /** What was written somewhere else and is shown here, but isn't in the library. */
  private followed: Live | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private current: View;
  private failing = false;

  private constructor(
    private readonly library: Library,
    private editor: Editor,
    private entry: Entry,
    private logged: number,
    private next: number,
    private readonly release: () => void,
  ) {
    this.current = editor.view();
    this.recent = { at: changes(entry), changes: [] };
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
    this.onChange = () => {};
    this.onReplaced = () => {};
    // A document nothing was ever put in isn't worth a place in the list.
    const empty = this.entry.title === "" && this.current.layers.length === 0;
    if (this.next === 0 && !this.followed && empty && !this.wanted) {
      void this.library.remove([this.entry.id]);
    }
    this.release();
    this.editor.free();
  }

  id(): string {
    return this.entry.id;
  }

  /** Goes up with every change. */
  changed(): number {
    return changes(this.entry);
  }

  /** Whether everything done here is in the library, or on its way there. */
  saved(): boolean {
    return !this.failing;
  }

  // spec: SYN#fetching
  /**
   * Carries on with a version from the account, unless something changed here since it was
   * `expected`. Returns whether it did. Also shows what was written since, if it's known.
   */
  replace(
    entry: Entry,
    saved: string,
    synced: Synced,
    expected: number,
    live: Live | undefined,
  ): boolean {
    if (this.failing || changes(this.entry) !== expected) return false;
    const before = this.followed;
    this.swap(Editor.restore(saved, []));
    this.entry = entry;
    this.recent = { at: changes(entry), changes: [] };
    if (live) {
      // More may have come since it was asked for.
      const known = before?.writer === live.writer ? before.changes.slice(live.at - before.at) : [];
      const contiguous = before !== undefined && before.at <= live.at;
      const longer = contiguous && known.length > live.changes.length;
      this.show({ ...live, changes: longer ? known : live.changes });
    }
    this.next = 0;
    this.logged = 0;
    clearTimeout(this.timer);
    this.keep(this.library.receive(entry, saved, synced, expected).then(() => {}));
    this.onReplaced();
    return true;
  }

  private swap(editor: Editor): void {
    this.editor.free();
    this.editor = editor;
    this.current = editor.view();
    this.followed = undefined;
  }

  // spec: SYN#writing
  /** Shows what was written somewhere else since the version this document is at. */
  async follow(live: Live): Promise<void> {
    if (this.failing) return;
    const { followed } = this;
    if (followed?.writer === live.writer && followed.at === live.at) {
      this.more(live.writer, live.at, live.changes);
      return;
    }
    if (followed) {
      const stored = await this.library.load(this.entry.id);
      // It may have been closed, replaced or followed further meanwhile.
      if (!stored || this.followed !== followed) return;
      this.swap(editorOf(stored));
      this.entry = stored.entry;
    }
    this.show(live);
    this.onReplaced();
  }

  /**
   * Shows more of what is being written, given how many changes were made before it. Returns
   * whether that follows on from what is shown.
   */
  more(writer: string, from: number, written: Change[]): boolean {
    const { followed } = this;
    if (followed?.writer !== writer) return false;
    const end = followed.at + followed.changes.length;
    if (from > end) return false;
    const missing = written.slice(end - from);
    if (missing.length === 0) return true;
    this.show({ ...followed, changes: missing }, followed.changes);
    this.onReplaced();
    return true;
  }

  private show(live: Live, after: Change[] = []): void {
    // Folding would keep what's shown as if it had been written here.
    clearTimeout(this.timer);
    this.followed = { ...live, changes: [...after, ...live.changes] };
    for (const { ops, title, edited } of live.changes) {
      if (ops) this.editor.follow(ops);
      if (title !== undefined) this.entry = { ...this.entry, title };
      if (edited !== undefined) this.entry = { ...this.entry, editedAt: edited };
    }
    this.current = this.editor.view();
    if (this.current.editable) {
      this.entry = { ...this.entry, opening: openingOf(this.current.text) };
    }
  }

  /** Makes what was written somewhere else part of what is written here. */
  private adopt(): void {
    const { followed } = this;
    if (!followed) return;
    this.followed = undefined;
    if (followed.changes.length === 0) return;
    const ops = followed.changes.flatMap((change) => change.ops ?? []);
    const count = changes(this.entry) + followed.changes.length;
    this.entry = { ...this.entry, changed: count };
    this.recent.changes.push(...followed.changes);
    if (!this.failing) this.keep(this.library.append(this.entry, this.next, ops));
    this.next += ops.length;
    this.logged += ops.length;
  }

  /** What changed here after the first `at` changes, if that's still known. */
  since(at: number): Change[] | undefined {
    if (at < this.recent.at || at > this.changed()) return undefined;
    return this.recent.changes.slice(at - this.recent.at);
  }

  /** Lets go of what changed here in the first `at` changes. */
  forget(at: number): void {
    const kept = this.since(at);
    if (kept) this.recent = { at, changes: kept };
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
    if (this.locked || title.trim() === this.entry.title) return;
    this.adopt();
    // Named by the author, it's a document like any other.
    const { other: _, ...entry } = this.entry;
    this.entry = { ...entry, title: title.trim(), changed: changes(entry) + 1 };
    this.recent.changes.push({ title: this.entry.title });
    this.keep(this.library.describe(this.entry));
    this.onChange();
  }

  /** Runs an action on the editor and saves what it did. Returns the refusal, if refused. */
  run(action: (editor: Editor) => Op[]): string | undefined {
    if (this.locked) return "elsewhere";
    let ops: Op[];
    try {
      ops = action(this.editor);
    } catch (error) {
      if (typeof error === "string") return error;
      throw error;
    }
    if (ops.length === 0) return undefined;
    this.adopt();
    this.current = this.editor.view();
    // A preview shows other text than the document's own.
    const opening = this.current.editable ? openingOf(this.current.text) : this.entry.opening;
    this.entry = {
      ...this.entry,
      opening,
      editedAt: Date.now(),
      changed: changes(this.entry) + 1,
    };
    this.recent.changes.push({ ops, edited: this.entry.editedAt });
    // After a failure the log has a gap, so nothing more can go in it until it's folded.
    if (!this.failing) this.keep(this.library.append(this.entry, this.next, ops));
    this.next += ops.length;
    this.logged += ops.length;
    this.foldSoon();
    this.onChange();
    return undefined;
  }

  /** The layer of the transcript put in last. */
  /** What there is to rework of a transcript, or why there isn't. */
  reworkable(transcript: string): { text: string } | { refusal: string } {
    try {
      return { text: this.editor.reworkable(transcript) };
    } catch (error) {
      if (typeof error === "string") return { refusal: error };
      throw error;
    }
  }

  transcriptLayer(): LayerId | undefined {
    return this.editor.transcriptLayer();
  }

  /** What floating layers cover of a range of the text, with offsets in that range. */
  classified(from: number, to: number): Classified[] {
    return this.editor.classified(from, to);
  }

  /** What a range of the text is formatted as, with offsets in that range. */
  styled(from: number, to: number): Styled[] {
    return this.editor.styled(from, to);
  }

  /** What to hide of the text to hide what classification layers cover. */
  covered(layers: LayerId[]): Span[] {
    return layers.length > 0 ? this.editor.covered(layers) : [];
  }

  /**
   * The contents of a file with the text, without what the given classification layers cover, in
   * the form files with this extension have.
   */
  export(
    extension: string,
    style: Setting[],
    without: LayerId[],
  ): Uint8Array<ArrayBuffer> | undefined {
    try {
      const contents = this.editor.exportAs(extension, this.entry.title, style, without);
      return contents as Uint8Array<ArrayBuffer>;
    } catch (error) {
      if (error === "partlyComputable") return undefined;
      throw error;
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
    if (this.failing || this.followed) return;
    clearTimeout(this.timer);
    if (this.logged >= FOLD_AFTER) this.timer = setTimeout(() => this.fold(), PAUSE);
  }

  private fold(): void {
    this.adopt();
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
