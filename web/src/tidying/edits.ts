import { type Mishearing, mishearings } from "./sounds.js";

/** Where writing a text again has got to. */
interface State {
  /** How much of the text is written, in characters. */
  at: number;
  /** Whether a quotation is open. */
  open: boolean;
  /** Whether what is before here isn't as it was, so that the next word may lose or get a capital. */
  changed: boolean;
  /** The name being written in place of what was heard, and how much of it is. */
  name?: Mishearing;
  written: number;
}

const LETTER = /[\p{L}\p{M}\p{N}]/u;
const SPACE = /\s/u;
/** What can be left out, or put in after a word. */
const LEAVE = /[.,]/u;
const PUT = /[.,?!]/u;

function key({ at, open, changed, name, written }: State): string {
  return `${at} ${open} ${changed} ${name?.name ?? ""} ${name?.to ?? 0} ${written}`;
}

// spec: DIC#tidying-with-a-model
/**
 * A text being written again, in which only these can differ: quotation marks, the commas and
 * stops between words, the capital after one of those, and names that were heard as something else.
 */
export class Edits {
  private states: State[] = [{ at: 0, open: false, changed: true, written: 0 }];
  private last = "";
  private readonly names: Mishearing[];
  written = "";

  constructor(
    private readonly text: string,
    names: string[],
  ) {
    this.names = mishearings(text, names);
  }

  /** Whether the text may end here. */
  get done(): boolean {
    return this.states.some((s) => !s.name && !s.open && s.at === this.text.length);
  }

  /** Goes on with `more`, if that is one of the ways to. */
  take(more: string): boolean {
    let states = this.states;
    let last = this.last;
    for (const c of more) {
      const next = new Map<string, State>();
      for (const state of states) {
        for (const after of this.after(state, c, last)) next.set(key(after), after);
      }
      if (next.size === 0) return false;
      states = [...next.values()];
      last = c;
    }
    if (!more) return false;
    this.states = states;
    this.last = last;
    this.written += more;
    return true;
  }

  /** What can always come next: the rest of the name begun, or the text up to the end of a word. */
  rest(): string {
    const furthest = this.states.reduce((a, b) => (b.at > a.at ? b : a));
    const { at, name, written, open } = furthest;
    if (name) return name.name.slice(written);
    if (at === this.text.length) return open ? '"' : "";
    return /^\s*\S+/u.exec(this.text.slice(at))?.[0] ?? this.text.slice(at);
  }

  private after(state: State, c: string, last: string): State[] {
    const { text } = this;
    const { at, open, changed, name, written } = state;
    if (name) {
      if (!name.name.startsWith(c, written)) return [];
      const more = written + c.length;
      if (more < name.name.length) return [{ ...state, written: more }];
      return [{ at: name.to, open, changed: false, written: 0 }];
    }

    const states: State[] = [];
    const here = String.fromCodePoint(text.codePointAt(at) ?? 0);
    const left = at < text.length;
    const inWord = LETTER.test(last);
    const begins = left && LETTER.test(here) && !inWord;
    const go = (to: Partial<State>) =>
      states.push({ at, open, changed: false, written: 0, ...to });

    if (left && c === here) {
      if (c === '"') go({ at: at + 1, open: !open, changed: true });
      else go({ at: at + c.length, changed: changed && !LETTER.test(c) });
    } else if (begins && changed && c.toLowerCase() === here.toLowerCase()) {
      go({ at: at + here.length });
    }

    if (c === '"') {
      if (!open && begins && (!last || SPACE.test(last))) go({ open: true, changed: true });
      const ends = !left || SPACE.test(here);
      if (open && ends && last && !SPACE.test(last) && last !== '"') {
        go({ open: false, changed: true });
      }
    }

    // Between two words.
    if (inWord && at > 0) {
      const mark = LEAVE.test(here);
      const past = mark ? at + 1 : at;
      const gap = past === text.length || SPACE.test(text[past]!);
      if (gap && PUT.test(c) && c !== here) go({ at: past, changed: true });
      if (gap && mark && past < text.length && c === text[past]) {
        go({ at: past + 1, changed: true });
      }
    }

    if (begins) {
      for (const heard of this.names) {
        if (heard.from !== at || !heard.name.startsWith(c)) continue;
        if (heard.name.length === c.length) go({ at: heard.to });
        else states.push({ at, open, changed: false, name: heard, written: c.length });
      }
    }
    return states;
  }
}
