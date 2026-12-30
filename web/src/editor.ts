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
import { fromHtml } from "./rich.js";
import { CLIPPING, type Clipping, LINE, pack, unpack } from "./clipboard.js";
import {
  SCENE_BREAK,
  classesOf,
  describeStyled,
  ordinary,
  paragraphClass,
  sceneBreakAt,
  toHtml,
  valueOf,
  type Chosen,
} from "./format.js";
import {
  type Boundary,
  type Classified,
  type LayerId,
  type Mark,
  type Side,
  type Span,
  type Styled,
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
  /** What a range of the text is formatted as, with offsets in that range. */
  styled(from: number, to: number): Styled[];
  /**
   * Sends typed changes, in the order to apply them, to the core. For pasted text there is only
   * one, with what is classified and formatted of it if that is known.
   */
  changes(
    changes: Change[],
    side: Side | undefined,
    pasted: Omit<Clipping, "text"> | "plain" | undefined,
    chosen: Chosen,
  ): void;
  /** Formats a range of the text, or the paragraphs it touches. */
  format(styled: Styled[]): void;
  /** Says what formatting is chosen for what is typed next. */
  choosing(chosen: Chosen): void;
  /** Says that a change was refused, as it would alter hidden text. */
  covered(): void;
  undo(): void;
  redo(): void;
  selection(from: number, to: number): void;
  colour(layer: LayerId): string;
  describe(mark: Mark): string;
  label(layer: LayerId): string;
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
const paragraphStart = Decoration.line({ class: "paragraph-start" });
const sceneBreakLine = Decoration.line({ class: "scene-break-line" });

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

// spec: FMT#scene-breaks
class SceneBreakWidget extends WidgetType {
  override eq(): boolean {
    return true;
  }
  toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = "scene-break";
    el.setAttribute("role", "separator");
    el.setAttribute("aria-label", "Scene break");
    return el;
  }
}

const sceneBreak = Decoration.replace({ widget: new SceneBreakWidget() });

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
  // spec: FMT#formatting-of-text
  /** Gives the selection a value for a property, or what is typed next if there is none. */
  format(property: string, value: string): void;
  /** Puts a scene break at the cursor. */
  sceneBreak(): void;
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
  /** Formatting chosen for what is typed next where the cursor is. */
  let chosen: Chosen = {};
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
    const headings = new Map<number, string>();
    for (const s of view.styled) {
      const shown = s.paragraph && paragraphClass(s);
      if (shown) headings.set(s.from, shown);
    }
    for (const { from, to, look } of view.dressed) {
      const shown = classesOf(look);
      if (shown) ranges.push(Decoration.mark({ class: shown }).range(from, to));
    }
    const heads = new Map<number, string>();
    for (const { layer, styled } of view.styledBy) {
      const attributes = { style: `--c: ${host.colour(layer)}` };
      if (styled.paragraph) heads.set(styled.from, attributes.style);
      else {
        const mark = Decoration.mark({ class: "marked-format", attributes });
        ranges.push(mark.range(styled.from, styled.to));
      }
    }
    let heading: string | undefined;
    /** Whether the paragraph before is one that the next needn't be set apart from. */
    let apart = true;
    for (let n = 1; n <= state.doc.lines; n += 1) {
      const { from, to, text } = state.doc.line(n);
      const starts = from === 0 || view.text[from - 1] !== LINE;
      const ends = view.text[to] !== LINE;
      if (starts) heading = headings.get(from);
      if (heading) ranges.push(Decoration.line({ class: heading }).range(from));
      const style = starts && heads.get(from);
      if (style) {
        ranges.push(
          Decoration.line({ class: "marked-paragraph", attributes: { style } }).range(from),
        );
      }
      const breaks = starts && ends && text === SCENE_BREAK;
      if (breaks) {
        ranges.push(sceneBreakLine.range(from));
        if (!covered.some((c) => c.from < to && c.to > from)) {
          ranges.push(sceneBreak.range(from, to));
        }
      } else if (starts && !heading && !apart) ranges.push(paragraphStart.range(from));
      if (ends && n < state.doc.lines) ranges.push(paragraphEnd.range(from));
      if (ends) apart = breaks || heading !== undefined;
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
    const styled = host.styled(from, to);
    event.clipboardData.clearData();
    event.clipboardData.setData("text/plain", toPlain(text));
    event.clipboardData.setData("text/html", toHtml(current, from, to));
    const { styles } = current;
    const clipping = { text, classified, styled, styles };
    event.clipboardData.setData(CLIPPING, pack(host.document, clipping));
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
    const html = event.clipboardData?.getData("text/html");
    const put = (packed && unpack(host.document, packed)) || (html && fromHtml(html)) || some;
    if (!put) return false;
    event.preventDefault();
    cm.dispatch(cm.state.replaceSelection(lined(put.text)), {
      annotations: putting.of(put),
      scrollIntoView: true,
      userEvent: "input.paste",
    });
    return true;
  };

  const choose = (to: Chosen) => {
    chosen = to;
    host.choosing(to);
  };

  const format = (property: string, value: string) => {
    if (cm.state.readOnly) return;
    if (!current) return;
    const { from, to, empty } = cm.state.selection.main;
    const wanted = value || ordinary(current, { from, to }, chosen, property);
    if (empty) choose({ ...chosen, [property]: wanted });
    else host.format([{ from, to, paragraph: false, property, value: wanted }]);
  };

  const toggle = (property: string, value: string) => () => {
    if (!current) return true;
    const { main } = cm.state.selection;
    const now = valueOf(current, main, chosen, property);
    format(property, now === value ? "" : value);
    return true;
  };

  const heading = (value: string) => () => {
    if (cm.state.readOnly) return true;
    const { from, to } = cm.state.selection.main;
    host.format([{ from, to, paragraph: true, property: "heading", value }]);
    return true;
  };

  // What phones offer in their own menus.
  const offered: Record<string, () => boolean> = {
    formatBold: toggle("weight", "bold"),
    formatItalic: toggle("slant", "italic"),
    formatUnderline: toggle("underline", "single"),
    formatStrikeThrough: toggle("strike", "single"),
  };
  const beforeinput = (event: InputEvent): boolean => {
    const action = offered[event.inputType];
    if (!action) return false;
    event.preventDefault();
    return action();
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
        EditorView.domEventHandlers({ copy, cut, paste, beforeinput }),
        EditorView.theme({
          ".cm-scroller": { fontFamily: "Georgia, serif", fontSize: "17px", lineHeight: "1.7" },
        }),
        keymap.of([
          // spec: EDT#typing
          { key: "Enter", run: insertNewline, shift: newLine },
          // spec: FMT#formatting-of-text
          { key: "Mod-b", run: toggle("weight", "bold"), preventDefault: true },
          { key: "Mod-i", run: toggle("slant", "italic"), preventDefault: true },
          { key: "Mod-u", run: toggle("underline", "single"), preventDefault: true },
          { key: "Mod-Alt-0", run: heading(""), preventDefault: true },
          { key: "Mod-Alt-1", run: heading("1"), preventDefault: true },
          { key: "Mod-Alt-2", run: heading("2"), preventDefault: true },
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
          const formats =
            current?.styledBy.filter(({ styled: s }) =>
              s.paragraph
                ? s.from <= pos && !current!.text.slice(s.from, pos).includes("\n")
                : s.from <= pos && pos <= s.to,
            ) ?? [];
          if (marks.length === 0 && formats.length === 0) return null;
          return {
            pos,
            create: () => {
              const dom = document.createElement("div");
              dom.className = "mark-tooltip";
              const say = (layer: LayerId, what: string) => {
                const line = document.createElement("div");
                line.style.setProperty("--c", host.colour(layer));
                line.textContent = what;
                dom.append(line);
              };
              for (const m of marks) say(m.layer, host.describe(m));
              for (const { layer, styled } of formats) {
                say(layer, `${host.label(layer)}: ${describeStyled(styled, current!.styles)}`);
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
          const moves = tr.selection && !tr.annotation(fromCore);
          if (
            moves &&
            !tr.selection!.eq(target.state.selection) &&
            Object.keys(chosen).length > 0
          ) {
            choose({});
          }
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
        const { classified, styled, styles } = put ?? {};
        const known = classified && styled && styles && { classified, styled, styles };
        const pasted = known ?? (tr.isUserEvent("input.paste") ? "plain" : undefined);
        const wanted = chosen;
        if (Object.keys(wanted).length > 0) choose({});
        // Applied here at once, then reconciled with the core's projection.
        target.update([tr]);
        host.changes(changes.toReversed(), side, pasted, wanted);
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
    format,
    sceneBreak() {
      if (cm.state.readOnly || !current) return;
      const { from, to } = cm.state.selection.main;
      const after = current.text.slice(0, from) + current.text.slice(to);
      const { text, skip } = sceneBreakAt(after, from);
      cm.dispatch({
        changes: { from, to, insert: text },
        selection: { anchor: from + text.length + skip },
        scrollIntoView: true,
        userEvent: "input",
      });
    },
    focus() {
      cm.focus();
    },
    destroy() {
      cm.destroy();
    },
  };
}
