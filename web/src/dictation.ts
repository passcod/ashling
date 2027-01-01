import { createSignal, onSettled } from "solid-js";
import { findAsides, transcribe } from "./account.js";
import type { Editor } from "./editor.js";
import type { Library } from "./library.js";
import { Again } from "./listening/again.js";
import { Listener, type Part } from "./listening/listener.js";
import type { Preview } from "./listening/live.js";
import { Remote } from "./listening/remote.js";
import { after, enough, samplesOf } from "./listening/sound.js";
import { NARROW } from "./narrow.js";
import { type Aside, type LayerId, withoutFillers } from "./pkg/ashling_wasm.js";
import { NONE, SERVICE } from "./recognition/choices.js";
import { recognition as theRecognition } from "./recognition/recognition.js";
import type { RecordingSync } from "./recording-sync.js";
import { Recorder, type Recording, Recordings, type Revision } from "./recordings.js";

/** How much of what was said before a passage to go by when sorting it, in characters. */
const BEFORE = 1000;

const NOT_PUT_IN = "The transcript is ready, but couldn't be put in. It's with the recording.";
const NOT_YET =
  "Some of what you said isn't in the text yet. It's recorded, and Ashling keeps trying.";

const NOT_SENT =
  "This browser couldn't recognise it. Press Transcribe next to the recording to have ElevenLabs do it instead.";

/** A recording being written as it's made. */
interface Writing {
  listener: Listener | undefined;
  /** What is yet to be transcribed. */
  parts: Part[];
  /** Whether the parts can't be relied on, which leaves the rest for when it stops. */
  lost: boolean;
}

/** What was found not to be meant for the text, and in how much of a transcript. */
interface Sorted {
  length: number;
  marks: Aside[];
}

function shifted(marks: Aside[], by: number): Aside[] {
  return marks.map((m) => ({ ...m, from: m.from + by, to: m.to + by }));
}

function why(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export interface Page {
  document: string;
  library: Library;
  sync: RecordingSync;
  editor: () => Editor | undefined;
  signedIn: () => boolean;
  /** Puts a transcript in the text, and what it was tidied to, in the layers of what `more` is more of. Returns why, if it can't be. */
  insert: (
    at: number,
    transcript: string,
    tidied: string | undefined,
    more: LayerId | undefined,
  ) => string | undefined;
  /** The layer of the transcript put in last. */
  layer: () => LayerId | undefined;
  /** What there is to rework of a transcript put in, or why there isn't. */
  reworkable: (transcript: string) => { text: string } | { refusal: string };
  /** Changes that to what was made of it. Returns why, if it can't. */
  rework: (transcript: string, was: string, reworked: string) => string | undefined;
  /** Marks what isn't meant for the text in a transcript put in. Returns why, if it can't. */
  mark: (transcript: string, marks: Aside[]) => string | undefined;
  /** Says whether there are recordings, which make even an empty document worth keeping. */
  want: (wanted: boolean) => void;
}

export type Dictation = ReturnType<typeof createDictation>;

/** Recording in an open document, and putting what was said in it. */
export function createDictation(page: Page) {
  const [kept, setKept] = createSignal<Recording[]>([]);
  const [message, setMessage] = createSignal<string>();
  const [trouble, setTrouble] = createSignal<string>();
  const [starting, setStarting] = createSignal(false);
  const [recorder, setRecorder] = createSignal<Recorder>();
  const [time, setTime] = createSignal(0);
  /** The recordings being transcribed, or waiting for it. */
  const [transcribing, setTranscribing] = createSignal<string[]>([]);
  /** Whether to ask about that before recording. */
  const [asking, setAsking] = createSignal(false);
  /** Whether the recording being made is written as it is. */
  const [writing, setWriting] = createSignal(false);
  const recognition = theRecognition();
  let current: Recorder | undefined;
  let currentWriting: Writing | undefined;
  /** The layers that the transcripts put in are in, by recording. */
  const layers = new Map<string, LayerId | undefined>();
  const sorted = new Map<string, Sorted>();
  /** The one to transcribe once it has stopped. */
  let wanted: string | undefined;
  let queue: Promise<void> = Promise.resolve();
  let left = false;

  const say = (error: unknown) => setMessage(why(error));

  // spec: DIC#recordings
  const refresh = async () => {
    const [all, documents] = await Promise.all([
      Recordings.all().then((recordings) => recordings.list()),
      page.library.list(),
    ]);
    if (left) return;
    const others = new Set(documents.map((d) => d.id));
    others.delete(page.document);
    const mine = all.filter((r) => !others.has(r.document ?? "") && r.id !== current?.id);
    page.want(current !== undefined || mine.some((r) => r.document === page.document));
    setKept(mine);
  };

  const attempt = async (action: (recordings: Recordings) => Promise<void>) => {
    setMessage(undefined);
    try {
      await action(await Recordings.all());
    } catch (error) {
      say(error);
    }
    await refresh().catch(say);
    page.sync.soon();
  };

  // spec: DIC#recording
  const warn = (event: BeforeUnloadEvent) => {
    if (current) event.preventDefault();
  };

  onSettled(() => {
    refresh().catch(say);
    if (page.signedIn()) void recognition.look();
    page.sync.onChange = () => void refresh().catch(say);
    page.sync.soon();
    const ticking = setInterval(() => {
      if (current) setTime(Date.now() - current.startedAt);
    }, 250);
    addEventListener("beforeunload", warn);
    return () => {
      left = true;
      page.sync.onChange = () => {};
      clearInterval(ticking);
      removeEventListener("beforeunload", warn);
      current?.stop();
    };
  });

  const know = async (id: string): Promise<Recording> => {
    const known = current?.id === id ? current.recording : await (await Recordings.all()).get(id);
    if (!known || known.deleted) throw new Error("That recording was deleted.");
    return known;
  };

  const note = async (id: string, revision: Revision): Promise<void> => {
    if (current?.id === id) current.describe(revision);
    else await (await Recordings.all()).revise(id, revision);
  };

  /** What is said in some sound, which the author may have `asked` for. */
  const recognise = async (sound: Blob, asked: boolean): Promise<string> => {
    await recognition.look();
    const { text } = recognition.choices();
    // spec: DIC#what-is-used-by-default
    if (text === SERVICE && !asked && !recognition.maySend()) throw new Error(NOT_SENT);
    if (text === SERVICE) return transcribe(sound, recognition.hints());
    const samples = await samplesOf(sound);
    if (!enough(samples)) return "";
    return (await recognition.recognise(text, samples, false))?.text ?? "";
  };

  /** Has more of a recording transcribed, up to `through` or else all that is left. */
  const hear = async (
    id: string,
    sound: Blob | undefined,
    asked: boolean,
    through?: number,
  ): Promise<void> => {
    const heard = sound ? await recognise(sound, asked) : "";
    const { transcript, placed, put } = await know(id);
    if (!heard) return note(id, { through });
    const inText = placed ? (put ?? [...(transcript ?? "")].length) : undefined;
    // Kept before anything else can go wrong.
    await note(id, {
      transcript: transcript ? `${transcript} ${heard}` : heard,
      through,
      put: inText,
    });
  };

  /** Finds what isn't meant for the text, or nothing if that isn't looked for. */
  const sort = async (said: string, before: string): Promise<Aside[] | undefined> => {
    const by = recognition.choices().sort;
    if (by === NONE) return undefined;
    return by === SERVICE ? findAsides(said, before) : recognition.sort(said, before);
  };

  // spec: DIC#what-isnt-the-text
  /** Marks what isn't meant for the text in what was just put in, once that is known. */
  const mark = async (id: string, transcript: string, from: number): Promise<void> => {
    try {
      const letters = [...transcript];
      const said = letters.slice(from).join("").trimStart();
      const start = letters.length - [...said].length;

      let marks = (await know(id)).marks?.filter((m) => m.from >= start);
      if (marks) {
        marks = shifted(marks, -start);
      } else {
        const before = letters.slice(0, start).join("").slice(-BEFORE);
        marks = await sort(said, before);
        if (!marks) return;
        const others = (from > 0 && sorted.get(id)) || { length: 0, marks: [] };
        sorted.set(id, {
          length: others.length + letters.length - from,
          marks: [...others.marks, ...shifted(marks, start)],
        });
        await keepMarks(id);
      }
      const refusal = left ? undefined : page.mark(said, marks);
      if (refusal !== undefined) throw new Error(refusal);
    } catch (error) {
      if (!left) setMessage(`Notes and instructions aren't marked this time. ${why(error)}`);
    }
  };

  /** Keeps what isn't meant for the text with a recording, if all of it was sorted. */
  const keepMarks = async (id: string): Promise<void> => {
    const { transcript, through, marks } = await know(id);
    const found = sorted.get(id);
    if (marks || !transcript || through !== undefined) return;
    if (found?.length !== [...transcript].length) return;
    sorted.delete(id);
    await note(id, { marks: found.marks.toSorted((a, b) => a.from - b.from) });
    page.sync.soon();
  };

  // spec: DIC#putting-a-transcript-in-the-document
  /** What was said as a model tidies it, or nothing if none does or it can't. */
  const tidy = async (said: string): Promise<string | undefined> => {
    try {
      return (await recognition.change("tidy", withoutFillers(said)))?.text;
    } catch (error) {
      if (!left) setMessage(`The text isn't tidied this time. ${why(error)}`);
      return undefined;
    }
  };

  /** Puts in whatever of a transcript isn't in the text yet, or all of it again. */
  const putIn = async (
    id: string,
    again: boolean,
    /** Called right before it's in the text. */
    ready = () => {},
  ): Promise<void> => {
    const { transcript = "", placed, put } = await know(id);
    const letters = [...transcript];
    const from = placed && !again ? (put ?? letters.length) : 0;
    const rest = letters.slice(from).join("").trim();
    if (left || !rest) return;
    const tidied = await tidy(rest);
    // It's with the recording, for the next time.
    if (left) return;
    ready();
    const editor = page.editor();
    const at = editor?.held(id) ?? editor?.cursor() ?? 0;
    const refusal = page.insert(at, rest, tidied, again ? undefined : layers.get(id));
    if (refusal !== undefined) throw new Error(`${NOT_PUT_IN} ${refusal}`);
    layers.set(id, page.layer());
    await note(id, { document: page.document, placed: true, put: undefined });
    void mark(id, transcript, from);
  };

  // spec: DIC#reworking-with-a-model
  /** Changes what was said, where it's in the text, to what its author would have typed. */
  const reworkNow = async (id: string): Promise<void> => {
    const { transcript } = await know(id);
    if (left || !transcript) return;
    try {
      const found = page.reworkable(transcript);
      if ("refusal" in found) throw new Error(found.refusal);
      const reworked = await recognition.change("rework", found.text);
      if (left || !reworked) return;
      const refusal = page.rework(transcript, found.text, reworked.text);
      if (refusal !== undefined) throw new Error(refusal);
      if (reworked.left) {
        setMessage("Some of it was left as you said it, as the model strayed too far from that.");
      }
    } catch (error) {
      if (!left) setMessage(`What you said isn't reworked. ${why(error)}`);
    }
  };

  const rework = ({ id }: Recording): Promise<void> => {
    setMessage(undefined);
    if (!recognition.agree()) return Promise.resolve();
    setTranscribing((ids) => [...ids, id]);
    queue = queue.then(async () => {
      await reworkNow(id);
      if (!left) setTranscribing((ids) => ids.filter((other) => other !== id));
    });
    return queue;
  };

  // spec: DIC#transcription
  /**
   * Puts what was said in the document, having it transcribed first if it hasn't been.
   * What is in it already is only put in `again` if that's wanted. `asked` is whether the author
   * asked for this recording.
   */
  const write = (recording: Recording, again = false, asked = true): Promise<void> => {
    setMessage(undefined);
    const unheard = recording.transcript === undefined || recording.through !== undefined;
    if (asked && unheard && !recognition.agree()) return Promise.resolve();
    const { id } = recording;
    const editor = page.editor();
    if (editor?.held(id) === undefined) editor?.hold(id);
    setTranscribing((ids) => [...ids, id]);
    // One at a time, so that they go in in the order they were asked for.
    queue = queue.then(async () => {
      try {
        const known = await know(id);
        const { transcript, through } = known;
        if (transcript === undefined || through !== undefined) {
          const sound = await page.sync.sound(known);
          await hear(id, through === undefined ? sound : await after(sound, through), asked);
          if ((await know(id)).transcript === undefined) {
            throw new Error("No words were heard in that recording.");
          }
        }
        await putIn(id, again);
        await keepMarks(id);
        const { rework: by, always } = recognition.choices();
        if (always && by !== NONE) await reworkNow(id);
      } catch (error) {
        say(error);
      }
      page.sync.soon();
      if (left) return;
      page.editor()?.release(id);
      setTranscribing((ids) => ids.filter((other) => other !== id));
      await refresh().catch(say);
    });
    return queue;
  };

  // spec: DIC#writing-while-recording
  /** Writes the parts of a recording that ended, unless one can't be, which is then tried again. */
  const writeParts = async (id: string, now: Writing): Promise<void> => {
    try {
      for (let part; !now.lost && (part = now.parts[0]);) {
        // oxlint-disable-next-line no-await-in-loop -- in the order they were said
        await hear(
          id,
          part.spoken ? part.sound : undefined,
          false,
          part.last ? undefined : part.through,
        );
        now.parts.shift();
        let shown = true;
        // What was heard of it stays in sight until then.
        const ready = () => {
          if (shown) now.listener?.done();
          shown = false;
        };
        try {
          // oxlint-disable-next-line no-await-in-loop -- as above
          await putIn(id, false, ready);
        } finally {
          ready();
        }
        setMessage((m) => (m?.startsWith(NOT_YET) ? undefined : m));
      }
    } catch (error) {
      if (!left) setMessage(`${NOT_YET} (${why(error)})`);
    }
  };

  const previewer = (): Preview | undefined => {
    const { preview, every, window } = recognition.choices();
    if (preview === NONE) return undefined;
    if (preview === SERVICE)
      return (rate, changed) => new Remote(recognition.hints(), rate, changed);
    const hears = async (sound: Int16Array<ArrayBuffer>) => {
      // It may have turned out to be too much since.
      if (recognition.choices().preview !== preview) return undefined;
      return (await recognition.recognise(preview, sound, true))?.text;
    };
    return (rate, changed) => new Again(hears, { every, window }, rate, changed);
  };

  const listen = async (made: Recorder): Promise<Writing> => {
    const now: Writing = { listener: undefined, parts: [], lost: false };
    const { id } = made;
    try {
      now.listener = await Listener.start(made.microphone, previewer(), made.startedAt, {
        heard: (texts) => page.editor()?.preview(id, texts.join(" ")),
        part(part) {
          now.lost ||= now.listener?.missed ?? true;
          if (now.lost) return;
          now.parts.push(part);
          queue = queue.then(() => writeParts(id, now));
        },
      });
    } catch (error) {
      // It's still being recorded, and is written once it stops.
      console.warn("What is said can't be shown as it's recorded.", error);
      now.lost = true;
    }
    return now;
  };

  const record = async () => {
    // spec: DIC#writing-while-recording
    setStarting(true);
    if (page.signedIn()) await recognition.look();
    if (page.signedIn() && recognition.unanswered()) {
      setAsking(true);
      setStarting(false);
      return;
    }
    if (recognition.live() && page.signedIn()) void recognition.prepare();
    await attempt(async (recordings) => {
      const started = await Recorder.start(recordings, page.document, {
        trouble: (reason) =>
          setTrouble(reason && `The recording isn't being saved. Trying again. (${reason})`),
        ended: (recording, asked) => {
          currentWriting?.listener?.stop();
          current = undefined;
          page.sync.soon();
          if (left) return;
          setRecorder(undefined);
          setTrouble(undefined);
          // spec: DIC#recording
          if (!asked) setMessage("Recording stopped: the microphone was lost.");
          if (wanted === recording.id || currentWriting) {
            void write(recording, false, wanted === recording.id);
          } else {
            page.editor()?.release(recording.id);
          }
          currentWriting = undefined;
          setWriting(false);
          void refresh().catch(say);
        },
      });
      current = started;
      if (left) {
        started.stop();
        return;
      }
      page.editor()?.hold(started.id);
      if (recognition.live() && page.signedIn()) {
        const now = await listen(started);
        // It may have ended meanwhile.
        if (current !== started) {
          now.listener?.stop();
          return;
        }
        currentWriting = now;
        setWriting(true);
      }
      setTime(0);
      setRecorder(started);
    });
    setStarting(false);
  };

  const focus = () => {
    if (!matchMedia(NARROW).matches) page.editor()?.focus();
  };

  const stop = (andWrite: boolean) => {
    if (andWrite) wanted = current?.id;
    currentWriting?.listener?.stop();
    current?.stop();
    focus();
  };

  // spec: DIC#recordings
  const add = (file: File) =>
    attempt((recordings) =>
      recordings.keep(
        {
          id: crypto.randomUUID(),
          name: file.name,
          at: Date.now(),
          type: file.type,
          document: page.document,
        },
        0,
        [file],
      ),
    );

  return {
    kept,
    message,
    trouble,
    starting,
    recorder,
    time,
    transcribing,
    asking,
    writing,
    recognition,
    answered() {
      setAsking(false);
      focus();
    },
    attempt,
    record,
    stop,
    write,
    rework,
    add,
    sound: (recording: Recording) => page.sync.sound(recording),
  };
}
