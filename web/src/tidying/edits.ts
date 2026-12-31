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

/** What taking something would do. */
export interface Outlook {
  /** The words that only a name is now written in place of. */
  replacing: string | undefined;
  /** Whether a quotation is opened that wasn't there, or closed, or opened right after another. */
  quoting: "open" | "close" | "again" | undefined;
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
    return this.states.some((s) => !s.open && this.reached(s) === this.text.length);
  }

  /** What going on with `more` would do, or nothing if that isn't one of the ways to. */
  consider(more: string): Outlook | undefined {
    const states = this.follow(more);
    if (!states) return undefined;
    const name = states.every((s) => s.name) ? states[0]!.name : undefined;
    const already = this.states.every((s) => s.name);
    return {
      replacing: name && !already ? this.text.slice(name.from, name.to) : undefined,
      quoting: this.quoting(more, states),
    };
  }

  private quoting(more: string, states: State[]): Outlook["quoting"] {
    if (!more.includes('"') || states.some((s) => this.text[s.at - 1] === '"')) return undefined;
    if (!states.some((s) => s.open)) return "close";
    return /"\s*"/u.test(this.written.slice(-2) + more) ? "again" : "open";
  }

  /** Goes on with `more`, if that is one of the ways to. */
  take(more: string): boolean {
    const states = this.follow(more);
    if (!states) return false;
    this.states = states;
    this.last = more.at(-1)!;
    this.written += more;
    return true;
  }

  private follow(more: string): State[] | undefined {
    let states = this.states;
    let last = this.last;
    for (const c of more) {
      const next = new Map<string, State>();
      for (const state of states) {
        for (const after of this.after(state, c, last)) next.set(key(after), after);
      }
      if (next.size === 0) return undefined;
      states = [...next.values()];
      last = c;
    }
    return more ? states : undefined;
  }

  /** How much of the text a state is through, or nothing while it's in a name. */
  private reached({ at, name, written }: State): number | undefined {
    if (!name) return at;
    return written === name.name.length ? name.to : undefined;
  }

  /** The names that can come next in place of what was heard, or the rest of one begun. */
  offers(): string[] {
    const offered = this.states.flatMap((state) => {
      const at = this.reached(state);
      if (at === undefined) return [state.name!.name.slice(state.written)];
      const gap = /^\s*/u.exec(this.text.slice(at))![0];
      const here = this.names.filter((heard) => heard.from === at + gap.length);
      return here.map((heard) => gap + heard.name);
    });
    return [...new Set(offered)];
  }

  /** What can always come next: the rest of the name begun, or the text up to the end of a word. */
  rest(): string {
    const furthest = this.states.reduce((a, b) => (b.at > a.at ? b : a));
    const { name, written, open } = furthest;
    const at = this.reached(furthest);
    if (at === undefined) return name!.name.slice(written);
    if (at === this.text.length) return open ? '"' : "";
    return /^\s*\S+/u.exec(this.text.slice(at))?.[0] ?? this.text.slice(at);
  }

  private after(state: State, c: string, last: string): State[] {
    const { text } = this;
    const { open, changed, name, written } = state;
    if (name && written < name.name.length) {
      if (!name.name.startsWith(c, written)) return [];
      const more = written + c.length;
      return [{ ...state, written: more }];
    }

    // A name that is written out goes on from the end of what was heard.
    const at = name?.to ?? state.at;
    const states: State[] = [];
    const here = String.fromCodePoint(text.codePointAt(at) ?? 0);
    const left = at < text.length;
    const inWord = LETTER.test(last);
    const begins = left && LETTER.test(here) && !inWord;
    const go = (to: Partial<State>) => states.push({ at, open, changed: false, written: 0, ...to });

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
        states.push({ at, open, changed: false, name: heard, written: c.length });
      }
    }
    return states;
  }
}
