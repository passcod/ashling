import {
  Annotation,
  Compartment,
  EditorSelection,
  EditorState,
  StateEffect,
  StateField,
  type Range,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  WidgetType,
  hoverTooltip,
  keymap,
  type DecorationSet,
} from "@codemirror/view";
import { defaultKeymap, insertNewline } from "@codemirror/commands";
import { CLIPPING, type Clipping, LINE, pack, toHtml, unpack } from "./clipboard.js";
import {
  type Boundary,
  type Classified,
  type LayerId,
  type Mark,
  type Side,
  type Span,
  type View,
  fromPlain,
  toPlain,
} from "./pkg/ashling_wasm.js";

export interface Change {
  from: number;
  to: number;
  text: string;
}

export interface Host {
  /** Identifies the document. */
  document: string;
  /** What floating layers cover of a range of the text, with offsets in that range. */
  classified(from: number, to: number): Classified[];
  /**
   * Sends typed changes, in the order to apply them, to the core. For pasted text there is only
   * one, with what is `classified` of it.
   */
  changes(changes: Change[], side: Side | undefined, classified?: Classified[]): void;
  /** Says that a change was refused, as it would alter hidden text. */
  covered(): void;
  undo(): void;
  redo(): void;
  selection(from: number, to: number): void;
  colour(layer: LayerId): string;
  describe(mark: Mark): string;
}

/** A cursor sitting at a floating classification boundary, before or after it in text order. */
interface Slot {
  pos: number;
  side: Side;
}

const fromCore = Annotation.define<boolean>();
/** What a change puts in, where that isn't all in what is shown. */
const putting = Annotation.define<Partial<Clipping> & Pick<Clipping, "text">>();

const paragraphEnd = Decoration.line({ class: "paragraph-end" });

/** Text as it's shown: each new line is one, whether or not it starts a paragraph. */
function lined(text: string): string {
  return text.replaceAll(LINE, "\n");
}
const setDecorations = StateEffect.define<DecorationSet>();
const setSlot = StateEffect.define<Slot | null>();

const decorations = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setDecorations)) return e.value;
    return value.map(tr.changes);
  },
  provide: (field) => EditorView.decorations.from(field),
});

const slot = StateField.define<Slot | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setSlot)) return e.value;
    if (value && (tr.docChanged || tr.selection)) return null;
    return value;
  },
});

class MarkerWidget extends WidgetType {
  constructor(readonly colour: string) {
    super();
  }
  override eq(other: MarkerWidget): boolean {
    return other.colour === this.colour;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = "zero-width";
    el.style.setProperty("--c", this.colour);
    return el;
  }
}

class HiddenWidget extends WidgetType {
  constructor(readonly size: number) {
    super();
  }
  override eq(other: HiddenWidget): boolean {
    return other.size === this.size;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = "hidden-span";
    const what = this.size === 1 ? "1 character" : `${this.size} characters`;
    el.title = `Not computable with these layers unapplied: about ${what} hidden`;
    const bar = document.createElement("span");
    bar.className = "hidden-bar";
    bar.style.width = `${Math.min(16, 1 + Math.sqrt(this.size))}em`;
    el.append(bar, `${this.size} hidden`);
    return el;
  }
}

class BoundaryWidget extends WidgetType {
  constructor(
    readonly start: boolean,
    readonly colour: string,
  ) {
    super();
  }
  override eq(other: BoundaryWidget): boolean {
    return other.start === this.start && other.colour === this.colour;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = this.start ? "boundary start" : "boundary end";
    el.style.setProperty("--c", this.colour);
    return el;
  }
}

/** Stands for text the author chose to hide. */
class CoveredWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  override eq(other: CoveredWidget): boolean {
    return other.text === this.text;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = "covered";
    el.title = `Hidden: ${this.text}`;
    el.textContent = "⋯";
    return el;
  }
}

/** Shows where a transcript will go. */
class PlaceWidget extends WidgetType {
  constructor(readonly heard: string) {
    super();
  }
  override eq(other: PlaceWidget): boolean {
    return other.heard === this.heard;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.title = "What you're recording goes here";
    const place = document.createElement("span");
    place.className = "place";
    if (this.heard) {
      const heard = document.createElement("span");
      heard.className = "heard";
      heard.textContent = ` ${this.heard} `;
      el.append(heard);
    }
    el.append(place);
    return el;
  }
}

const cover = (widget: CoveredWidget) => Decoration.replace({ widget, covered: true });

/** The side of the boundary at the cursor where nothing chose one: outside the area. */
function outside(boundary: Boundary): Side {
  return boundary.start ? "before" : "after";
}

export interface Editor {
  /** Shows a view, which can be written in if it's `writable` and the core allows it. */
  sync(view: View, writable: boolean, covered: Span[]): void;
  /** Marks where the cursor is, to put something there later. */
  hold(place: string): void;
  /** Where that place now is, if it was marked. */
  held(place: string): number | undefined;
  release(place: string): void;
  /** Shows what was heard that is to go there. */
  preview(place: string, heard: string): void;
  /** Where the cursor is. */
  cursor(): number;
  /** Says that the view to show next has text put in at `at`, and is otherwise the same. */
  inserting(at: number): void;
  focus(): void;
  destroy(): void;
}

// spec: EDT#typing
function newLine(cm: EditorView): boolean {
  if (cm.state.readOnly) return false;
  cm.dispatch(cm.state.replaceSelection("\n"), {
    annotations: putting.of({ text: LINE }),
    scrollIntoView: true,
    userEvent: "input",
  });
  return true;
}

export function createEditor(parent: HTMLElement, host: Host): Editor {
  const readOnly = new Compartment();
  let current: View | undefined;
  /** What is hidden of the text, in order and apart. */
  let covered: Span[] = [];
  let editable = true;
  const places = new Map<string, number>();
  /** What was heard that is to go there. */
  const previews = new Map<string, string>();
  let insertion: number | undefined;
  /** Whether the author has put the cursor somewhere. */
  let placed = false;

  /** The boundaries to show, which aren't those of hidden text: nothing can go inside it. */
  const boundaries = (): Boundary[] =>
    current?.boundaries.filter(({ at }) => !covered.some((c) => c.from <= at && at <= c.to)) ?? [];
  const boundariesAt = (pos: number) => boundaries().filter((b) => b.at === pos);

  // spec: DIC#putting-a-transcript-in-the-document
  const cursor = () => (placed ? cm.state.selection.main.to : cm.state.doc.length);

  const build = (state: EditorState): DecorationSet => {
    const view = current;
    if (!view) return Decoration.none;
    const ranges: Range<Decoration>[] = [];
    // spec: DOC#text
    for (let n = 1; n < state.doc.lines; n += 1) {
      const { from, to } = state.doc.line(n);
      if (view.text[to] !== LINE) ranges.push(paragraphEnd.range(from));
    }
    for (const mark of view.marks) {
      const colour = host.colour(mark.layer);
      if (mark.from === mark.to) {
        ranges.push(
          Decoration.widget({ widget: new MarkerWidget(colour), side: 1 }).range(mark.from),
        );
      } else {
        ranges.push(
          Decoration.mark({
            class: "marked",
            attributes: { style: `--c: ${colour}` },
          }).range(mark.from, mark.to),
        );
      }
    }
    for (const h of view.hidden) {
      ranges.push(Decoration.widget({ widget: new HiddenWidget(h.size), side: 1 }).range(h.at));
    }
    const at = state.field(slot);
    for (const b of boundaries()) {
      // The widget goes on the far side of the cursor from where the cursor sits.
      const side = at && at.pos === b.at ? at.side : outside(b);
      ranges.push(
        Decoration.widget({
          widget: new BoundaryWidget(b.start, host.colour(b.layer)),
          side: side === "before" ? 1 : -1,
        }).range(b.at),
      );
    }
    // spec: LST#hiding-classified-text
    for (const { from, to } of covered) {
      const text = state.sliceDoc(from, to).trim();
      const widget = new CoveredWidget(text.length > 200 ? `${text.slice(0, 200)}…` : text);
      ranges.push(cover(widget).range(from, to));
    }
    // spec: DIC#putting-a-transcript-in-the-document
    const here = new Map<number, string>();
    for (const [place, offset] of places) {
      here.set(offset, [here.get(offset), previews.get(place)].filter(Boolean).join(" "));
    }
    for (const [offset, heard] of here) {
      ranges.push(Decoration.widget({ widget: new PlaceWidget(heard), side: 1 }).range(offset));
    }
    return Decoration.set(ranges, true);
  };

  const redraw = (cm: EditorView) => {
    cm.dispatch({
      effects: setDecorations.of(build(cm.state)),
      annotations: fromCore.of(true),
    });
  };

  // spec: EDT#cursor-at-a-floating-boundary
  const step = (direction: 1 | -1) => (cm: EditorView) => {
    const sel = cm.state.selection.main;
    if (!sel.empty) return false;
    const here = boundariesAt(sel.head);
    if (here.length === 0) return false;
    const side = cm.state.field(slot)?.side ?? outside(here[0]!);
    if (direction === 1 && side === "before") {
      cm.dispatch({ effects: setSlot.of({ pos: sel.head, side: "after" }) });
      redraw(cm);
      return true;
    }
    if (direction === -1 && side === "after") {
      cm.dispatch({ effects: setSlot.of({ pos: sel.head, side: "before" }) });
      redraw(cm);
      return true;
    }
    const next = sel.head + direction;
    if (next < 0 || next > cm.state.doc.length) return false;
    cm.dispatch({ selection: EditorSelection.cursor(next) });
    return true;
  };

  // spec: EDT#copying-and-pasting
  const copy = (event: ClipboardEvent, cm: EditorView): boolean => {
    const { from, to, empty } = cm.state.selection.main;
    if (empty || !current || !event.clipboardData) return false;
    const text = current.text.slice(from, to);
    const classified = host.classified(from, to);
    event.clipboardData.clearData();
    event.clipboardData.setData("text/plain", toPlain(text));
    event.clipboardData.setData("text/html", toHtml(text));
    event.clipboardData.setData(CLIPPING, pack(host.document, { text, classified }));
    event.preventDefault();
    return true;
  };

  const cut = (event: ClipboardEvent, cm: EditorView): boolean => {
    if (!copy(event, cm)) return false;
    if (!cm.state.readOnly) {
      cm.dispatch(cm.state.replaceSelection(""), { scrollIntoView: true, userEvent: "delete.cut" });
    }
    return true;
  };

  // spec: EDT#copying-and-pasting
  const paste = (event: ClipboardEvent, cm: EditorView): boolean => {
    if (cm.state.readOnly) return false;
    const packed = event.clipboardData?.getData(CLIPPING);
    const plain = event.clipboardData?.getData("text/plain") ?? "";
    // A single line may be one the editor component copied whole, which it puts back as one.
    const some = /[\r\n]./.test(plain) ? { text: fromPlain(plain) } : undefined;
    const put = (packed && unpack(host.document, packed)) || some;
    if (!put) return false;
    event.preventDefault();
    cm.dispatch(cm.state.replaceSelection(lined(put.text)), {
      annotations: putting.of(put),
      scrollIntoView: true,
      userEvent: "input.paste",
    });
    return true;
  };

  const cm = new EditorView({
    parent,
    state: EditorState.create({
      doc: "",
      extensions: [
        decorations,
        slot,
        // The cursor goes over hidden text in one step.
        EditorView.atomicRanges.of(({ state }) =>
          state
            .field(decorations)
            .update({ filter: (_from, _to, { spec }) => spec["covered"] === true }),
        ),
        readOnly.of(EditorState.readOnly.of(false)),
        EditorView.lineWrapping,
        EditorView.domEventHandlers({ copy, cut, paste }),
        EditorView.theme({
          ".cm-scroller": { fontFamily: "Georgia, serif", fontSize: "17px", lineHeight: "1.7" },
        }),
        keymap.of([
          // spec: EDT#typing
          { key: "Enter", run: insertNewline, shift: newLine },
          { key: "ArrowRight", run: step(1) },
          { key: "ArrowLeft", run: step(-1) },
          // spec: EDT#undo-and-redo
          { key: "Mod-z", run: () => (host.undo(), true), preventDefault: true },
          { key: "Mod-Shift-z", run: () => (host.redo(), true), preventDefault: true },
          { key: "Mod-y", run: () => (host.redo(), true), preventDefault: true },
          ...defaultKeymap,
        ]),
        // spec: LST#markings
        hoverTooltip((_view, pos) => {
          const marks = current?.marks.filter((m) => m.from <= pos && pos <= m.to) ?? [];
          if (marks.length === 0) return null;
          return {
            pos,
            create: () => {
              const dom = document.createElement("div");
              dom.className = "mark-tooltip";
              for (const m of marks) {
                const line = document.createElement("div");
                line.style.setProperty("--c", host.colour(m.layer));
                line.textContent = host.describe(m);
                dom.append(line);
              }
              return { dom };
            },
          };
        }),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            for (const [place, at] of places) places.set(place, update.changes.mapPos(at, 1));
          }
          if (update.selectionSet || update.docChanged) {
            const sel = update.state.selection.main;
            host.selection(sel.from, sel.to);
          }
        }),
      ],
    }),
    dispatchTransactions(trs, target) {
      for (const tr of trs) {
        // spec: LST#hiding-classified-text
        if (tr.docChanged && !tr.annotation(fromCore)) {
          let touched = false;
          tr.changes.iterChanges((from, to) => {
            touched ||= covered.some((c) => from < c.to && to > c.from);
          });
          if (touched) {
            host.covered();
            continue;
          }
        }
        if (tr.annotation(fromCore) === undefined && (tr.selection || tr.docChanged)) placed = true;
        if (!tr.docChanged || tr.annotation(fromCore)) {
          const before = target.state.selection.main.head;
          target.update([tr]);
          const head = target.state.selection.main.head;
          const here = boundariesAt(head);
          if (tr.selection && here.length > 0 && !tr.effects.some((e) => e.is(setSlot))) {
            const side: Side =
              before < head ? "before" : before > head ? "after" : outside(here[0]!);
            target.dispatch({ effects: setSlot.of({ pos: head, side }) });
            redraw(target);
          }
          continue;
        }
        const at = target.state.field(slot);
        const changes: Change[] = [];
        const put = tr.annotation(putting);
        tr.changes.iterChanges((from, to, _fromB, _toB, inserted) => {
          changes.push({ from, to, text: put?.text ?? inserted.toString() });
        });
        const side = at && changes.some((c) => c.from === at.pos) ? at.side : undefined;
        // Applied here at once, then reconciled with the core's projection.
        target.update([tr]);
        host.changes(changes.toReversed(), side, put?.classified);
      }
    },
  });

  return {
    sync(view: View, writable: boolean, hide: Span[]) {
      current = view;
      covered = hide;
      const doc = cm.state.doc.toString();
      const text = lined(view.text);
      const at = insertion;
      insertion = undefined;
      if (at !== undefined && text.length > doc.length) {
        const insert = text.slice(at, at + text.length - doc.length);
        const { main } = cm.state.selection;
        cm.dispatch({
          changes: { from: at, insert },
          // Ready to carry on after it, unless the author has gone elsewhere.
          ...((!placed || (main.empty && main.head === at)) && {
            selection: { anchor: at + insert.length },
          }),
          annotations: fromCore.of(true),
        });
      } else if (doc !== text) {
        // Only what differs, so that the cursor and the scroll stay by the text they were at.
        const most = Math.min(doc.length, text.length);
        let from = 0;
        while (from < most && doc[from] === text[from]) from += 1;
        let same = 0;
        while (same < most - from && doc.at(-1 - same) === text.at(-1 - same)) same += 1;
        cm.dispatch({
          changes: {
            from,
            to: doc.length - same,
            insert: text.slice(from, text.length - same),
          },
          annotations: fromCore.of(true),
        });
      }
      if (editable !== (writable && view.editable)) {
        editable = !editable;
        cm.dispatch({
          effects: readOnly.reconfigure(EditorState.readOnly.of(!editable)),
          annotations: fromCore.of(true),
        });
      }
      redraw(cm);
    },
    hold(place: string) {
      places.set(place, cursor());
      redraw(cm);
    },
    held: (place: string) => places.get(place),
    release(place: string) {
      previews.delete(place);
      if (places.delete(place)) redraw(cm);
    },
    preview(place: string, heard: string) {
      if (!places.has(place)) return;
      previews.set(place, heard);
      redraw(cm);
    },
    cursor,
    inserting(at: number) {
      insertion = at;
    },
    focus() {
      cm.focus();
    },
    destroy() {
      cm.destroy();
    },
  };
}
