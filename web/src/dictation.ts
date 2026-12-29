import { createSignal, onSettled } from "solid-js";
import { findAsides, transcribe } from "./account.js";
import { NARROW } from "./narrow.js";
import type { Editor } from "./editor.js";
import type { Library } from "./library.js";
import type { Aside } from "./pkg/ashling_wasm.js";
import type { RecordingSync } from "./recording-sync.js";
import { Recorder, type Recording, Recordings } from "./recordings.js";

/** Where the names to expect are kept in this browser. */
const NAMES = "ashling-names";

const NOT_KEPT_IN = "The transcript is ready, but couldn't be put in. It's with the recording.";

export interface Page {
  document: string;
  library: Library;
  sync: RecordingSync;
  editor: () => Editor | undefined;
  /** Puts a transcript in the text. Returns why, if it can't be. */
  insert: (at: number, transcript: string) => string | undefined;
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
  const [names, setNames] = createSignal(localStorage.getItem(NAMES) ?? "");
  let current: Recorder | undefined;
  /** The one to transcribe once it has stopped. */
  let wanted: string | undefined;
  let queue: Promise<void> = Promise.resolve();
  let left = false;

  const say = (error: unknown) =>
    setMessage(error instanceof Error ? error.message : String(error));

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

  // spec: DIC#putting-a-transcript-in-the-document
  /** Returns whether it was. */
  const place = (recording: Recording, transcript: string): boolean => {
    if (left) return false;
    const editor = page.editor();
    const at = editor?.held(recording.id) ?? editor?.cursor() ?? 0;
    const refusal = page.insert(at, transcript);
    if (refusal === undefined) return true;
    setMessage(`${NOT_KEPT_IN} ${refusal}`);
    return false;
  };

  // spec: DIC#what-isnt-the-text
  /** Marks what isn't meant for the text, once that is known. */
  const mark = async (recording: Recording, transcript: string): Promise<void> => {
    try {
      const marks = recording.marks ?? (await findAsides(transcript));
      if (!marks) return;
      if (!recording.marks) {
        await (await Recordings.all()).revise(recording.id, { marks });
        page.sync.soon();
      }
      const refusal = left ? undefined : page.mark(transcript, marks);
      if (refusal !== undefined) throw new Error(refusal);
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error);
      if (!left) setMessage(`Notes and instructions aren't marked this time. ${why}`);
    }
  };

  // spec: DIC#transcription
  /** Puts what was said in the document, having it transcribed first if it hasn't been. */
  const write = (recording: Recording): Promise<void> => {
    setMessage(undefined);
    const editor = page.editor();
    if (editor?.held(recording.id) === undefined) editor?.hold(recording.id);
    setTranscribing((ids) => [...ids, recording.id]);
    // One at a time, so that they go in in the order they were asked for.
    queue = queue.then(async () => {
      try {
        const recordings = await Recordings.all();
        const transcript =
          recording.transcript ?? (await transcribe(await page.sync.sound(recording), names()));
        // Kept before anything else can go wrong.
        if (recording.transcript === undefined) {
          await recordings.revise(recording.id, { transcript });
        }
        if (place(recording, transcript)) {
          await recordings.revise(recording.id, { document: page.document, placed: true });
          void mark(recording, transcript);
        }
      } catch (error) {
        say(error);
      }
      page.sync.soon();
      if (left) return;
      page.editor()?.release(recording.id);
      setTranscribing((ids) => ids.filter((id) => id !== recording.id));
      await refresh().catch(say);
    });
    return queue;
  };

  const record = async () => {
    setStarting(true);
    await attempt(async (recordings) => {
      const started = await Recorder.start(recordings, page.document, {
        trouble: (reason) =>
          setTrouble(reason && `The recording isn't being saved. Trying again. (${reason})`),
        ended: (recording, asked) => {
          current = undefined;
          page.sync.soon();
          if (left) return;
          setRecorder(undefined);
          setTrouble(undefined);
          // spec: DIC#recording
          if (!asked) setMessage("Recording stopped: the microphone was lost.");
          if (wanted === recording.id) {
            void write(recording);
          } else {
            page.editor()?.release(recording.id);
          }
          void refresh().catch(say);
        },
      });
      current = started;
      if (left) {
        started.stop();
        return;
      }
      page.editor()?.hold(started.id);
      setTime(0);
      setRecorder(started);
    });
    setStarting(false);
  };

  const stop = (andWrite: boolean) => {
    if (andWrite) wanted = current?.id;
    current?.stop();
    if (!matchMedia(NARROW).matches) page.editor()?.focus();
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
    names,
    expect(to: string) {
      setNames(to);
      localStorage.setItem(NAMES, to);
    },
    attempt,
    record,
    stop,
    write,
    add,
    sound: (recording: Recording) => page.sync.sound(recording),
  };
}
