import { For, Show, createSignal, onSettled } from "solid-js";
import { transcribe } from "./account.js";
import { download, fileName } from "./files.js";
import type { Library } from "./library.js";
import { Recorder, type Recording, Recordings } from "./recordings.js";
import { addDictated } from "./session.js";
import type { Sync } from "./sync.js";
import { UpdateBanner } from "./UpdateBanner.js";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

/** Where the names to expect are kept in this browser. */
const NAMES = "ashling-names";

function two(n: number): string {
  return String(n).padStart(2, "0");
}

function lasting(milliseconds: number): string {
  const seconds = Math.round(milliseconds / 1000);
  const [h, m, s] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60];
  return h > 0 ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

function called(recording: Recording): string {
  return recording.name || when.format(recording.at);
}

function extension(type: string): string {
  if (type.includes("mp4")) return "m4a";
  return type.includes("ogg") ? "ogg" : "webm";
}

export function RecordingsPage(props: {
  recordings: Recordings;
  kept: Recording[];
  library: Library;
  sync: Sync;
  open: (id: string) => void;
}) {
  const [kept, setKept] = createSignal<Recording[]>(() => props.kept);
  const [message, setMessage] = createSignal<string>();
  const [trouble, setTrouble] = createSignal<string>();
  const [starting, setStarting] = createSignal(false);
  const [recorder, setRecorder] = createSignal<Recorder>();
  const [time, setTime] = createSignal(0);
  const [transcribing, setTranscribing] = createSignal<string>();
  const [playing, setPlaying] = createSignal<{ id: string; address: string }>();
  const [names, setNames] = createSignal(localStorage.getItem(NAMES) ?? "");
  let picker: HTMLInputElement | undefined;
  /** Set once the page is left, so that nothing goes on from it. */
  let left = false;
  let current: Recorder | undefined;

  const refresh = async () => {
    if (!left) setKept(await props.recordings.list());
  };

  const attempt = async (action: () => Promise<void>) => {
    setMessage(undefined);
    try {
      await action();
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    }
    await refresh();
  };

  const silence = () => {
    const now = playing();
    if (now) URL.revokeObjectURL(now.address);
    setPlaying(undefined);
  };

  // spec: DIC#recording
  const warn = (event: BeforeUnloadEvent) => {
    if (current) event.preventDefault();
  };

  onSettled(() => {
    const ticking = setInterval(() => {
      if (current) setTime(Date.now() - current.startedAt);
    }, 250);
    addEventListener("beforeunload", warn);
    return () => {
      left = true;
      clearInterval(ticking);
      removeEventListener("beforeunload", warn);
      current?.stop();
      const now = playing();
      if (now) URL.revokeObjectURL(now.address);
    };
  });

  const record = async () => {
    setStarting(true);
    await attempt(async () => {
      silence();
      // It outlives the page if it's left, to save what remains.
      const own = await Recordings.open();
      try {
        current = await Recorder.start(own, {
          trouble: (reason) =>
            setTrouble(reason && `The recording isn't being saved. Trying again. (${reason})`),
          ended: (asked) => {
            current = undefined;
            own.close();
            if (left) return;
            setRecorder(undefined);
            setTrouble(undefined);
            // spec: DIC#recording
            if (!asked) setMessage("Recording stopped: the microphone was lost.");
            void refresh();
          },
        });
      } catch (error) {
        own.close();
        throw error;
      }
      if (left) current.stop();
      setTime(0);
      setRecorder(current);
    });
    setStarting(false);
  };

  // spec: DIC#recordings
  const add = async (input: HTMLInputElement) => {
    const file = input.files?.[0];
    if (!file) return;
    await attempt(() =>
      props.recordings.keep(
        { id: crypto.randomUUID(), name: file.name, at: Date.now(), type: file.type },
        0,
        [file],
      ),
    );
    // So that choosing the same file again counts as a change.
    input.value = "";
  };

  const play = (recording: Recording) =>
    attempt(async () => {
      const sound = await props.recordings.sound(recording);
      silence();
      setPlaying({ id: recording.id, address: URL.createObjectURL(sound) });
    });

  const save = (recording: Recording) =>
    attempt(async () => {
      const name =
        recording.name || fileName(`Recording ${called(recording)}`, extension(recording.type));
      download(name, recording.type, await props.recordings.sound(recording));
    });

  const remove = (recording: Recording) => {
    if (!confirm("Delete this recording? It can't be brought back.")) return;
    void attempt(async () => {
      if (playing()?.id === recording.id) silence();
      await props.recordings.delete(recording.id);
    });
  };

  // spec: DIC#transcription
  const write = async (recording: Recording) => {
    setTranscribing(recording.id);
    await attempt(async () => {
      const text = await transcribe(await props.recordings.sound(recording), names());
      const document = await addDictated(props.library, text);
      props.sync.push();
      props.library.announce();
      if (left) return;
      await props.recordings.keep({ ...recording, document }, 0, []);
      props.open(document);
    });
    setTranscribing(undefined);
  };

  return (
    <div class="app">
      <header class="bar">
        <a class="back" href="#" title="All documents">
          ‹ Documents
        </a>
        <h1>Recordings</h1>
        <span class="spacer" />
        <Show when={!recorder()}>
          <button onClick={() => picker?.click()}>
            Add<span class="wide"> audio file</span>
          </button>
          <button disabled={starting()} onClick={record}>
            Record
          </button>
        </Show>
        <input
          ref={(el) => (picker = el)}
          type="file"
          accept="audio/*"
          hidden
          onChange={(e) => add(e.currentTarget)}
        />
      </header>
      <UpdateBanner />
      <Show when={message()}>
        <div class="message" role="alert">
          {message()}
        </div>
      </Show>
      <Show when={trouble()}>
        <div class="message" role="alert">
          {trouble()}
        </div>
      </Show>
      <main class="documents recordings">
        <Show when={recorder()}>
          {(recording: () => Recorder) => (
            <p class="recording" role="status">
              <span class="light" aria-hidden="true" /> Recording
              <span role="timer">{lasting(time())}</span>
              <button onClick={() => recording().stop()}>Stop</button>
            </p>
          )}
        </Show>
        <p class="hint">
          Recordings stay in this browser, and aren't in your account. Transcribing one sends it to
          ElevenLabs, and makes a new document from it. <a href="/privacy">Privacy</a>
        </p>
        <label class="names">
          Names and unusual words to expect, one to a line
          <textarea
            rows={3}
            spellcheck={false}
            value={names()}
            onInput={(e) => {
              setNames(e.currentTarget.value);
              localStorage.setItem(NAMES, e.currentTarget.value);
            }}
          />
        </label>
        <Show when={kept().length === 0 && !recorder()}>
          <p class="hint">No recordings yet.</p>
        </Show>
        <ul>
          <For
            each={kept().filter((r) => recorder()?.startedAt !== r.at)}
            keyed={(r: Recording) => r.id}
          >
            {(recording) => (
              <li>
                <span class="name">{called(recording())}</span>
                <Show when={recording().length !== undefined}>
                  <span class="edited">{lasting(recording().length ?? 0)}</span>
                </Show>
                <Show when={recording().document}>
                  <a class="note" href={`#${recording().document}`}>
                    Document
                  </a>
                </Show>
                <span class="actions">
                  <button
                    class="quiet"
                    disabled={transcribing() !== undefined}
                    onClick={() => write(recording())}
                  >
                    {transcribing() === recording().id ? "Transcribing…" : "Transcribe"}
                  </button>
                  <button class="quiet" onClick={() => play(recording())}>
                    Play
                  </button>
                  <button class="quiet" onClick={() => save(recording())}>
                    Save<span class="wide"> to file</span>
                  </button>
                  <button
                    class="quiet"
                    disabled={transcribing() === recording().id}
                    onClick={() => remove(recording())}
                  >
                    Delete
                  </button>
                </span>
                <Show when={playing()?.id === recording().id}>
                  <audio controls autoplay src={playing()?.address} />
                </Show>
              </li>
            )}
          </For>
        </ul>
      </main>
    </div>
  );
}
