import { For, Show, createSignal, onSettled } from "solid-js";
import type { Dictation } from "./dictation.js";
import { download, fileName } from "./files.js";
import { type Recording, unsent } from "./recordings.js";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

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

// spec: DIC#recording
export function RecordingBar(props: { dictation: Dictation; signedIn: boolean }) {
  const { recorder, message, trouble, transcribing, time, stop } = props.dictation;
  return (
    <>
      <Show when={recorder()}>
        <div class="preview-banner recording-bar">
          <i class="light" aria-hidden="true" />
          <span>
            Recording <b role="timer">{lasting(time())}</b>
          </span>
          <Show when={props.signedIn}>
            <button onClick={() => stop(true)}>Stop and transcribe</button>
          </Show>
          <button onClick={() => stop(false)}>{props.signedIn ? "Just stop" : "Stop"}</button>
        </div>
      </Show>
      <Show when={transcribing().length > 0}>
        <div class="preview-banner" role="status">
          <span>Transcribing… You can keep writing or recording.</span>
        </div>
      </Show>
      <For each={[trouble(), message()].filter((m) => m !== undefined)}>
        {(text) => (
          <div class="message" role="alert">
            {text}
          </div>
        )}
      </For>
    </>
  );
}

// spec: DIC#recordings
export function RecordingsSection(props: {
  dictation: Dictation;
  blocked: boolean;
  signedIn: boolean;
}) {
  const { kept, names, expect, attempt, write, add, sound, transcribing } = props.dictation;
  const [playing, setPlaying] = createSignal<{ id: string; address: string }>();
  let picker: HTMLInputElement | undefined;
  let address: string | undefined;

  const silence = () => {
    if (address) URL.revokeObjectURL(address);
    address = undefined;
    setPlaying(undefined);
  };

  onSettled(() => () => {
    if (address) URL.revokeObjectURL(address);
  });

  const play = (recording: Recording) =>
    attempt(async () => {
      const heard = await sound(recording);
      silence();
      address = URL.createObjectURL(heard);
      setPlaying({ id: recording.id, address });
    });

  const save = (recording: Recording) =>
    attempt(async () => {
      const name =
        recording.name || fileName(`Recording ${called(recording)}`, extension(recording.type));
      download(name, recording.type, await sound(recording));
    });

  const remove = (recording: Recording) => {
    if (!confirm("Delete this recording? It can't be brought back.")) return;
    void attempt(async (recordings) => {
      if (playing()?.id === recording.id) silence();
      await recordings.delete(recording);
    });
  };

  const choose = async (input: HTMLInputElement) => {
    const file = input.files?.[0];
    if (file) await add(file);
    // So that choosing the same file again counts as a change.
    input.value = "";
  };

  return (
    <section class="recordings">
      <h2>Recordings</h2>
      <ul>
        <For each={kept()} keyed={(r) => r.id}>
          {(recording) => (
            <li>
              <div class="about">
                <b>{called(recording())}</b>
                <span class="hint">
                  {[
                    recording().length === undefined ? "" : lasting(recording().length ?? 0),
                    recording().placed ? "in the text" : "",
                    // spec: DIC#recordings-in-an-account
                    props.signedIn && unsent(recording()) ? "not uploaded yet" : "",
                  ]
                    .filter(Boolean)
                    .join(", ")}
                </span>
              </div>
              <div class="files">
                <button
                  disabled={props.blocked || transcribing().includes(recording().id)}
                  title="Goes where the cursor is"
                  onClick={() => write(recording())}
                >
                  {recording().transcript === undefined
                    ? "Transcribe"
                    : recording().placed
                      ? "Put in again"
                      : "Put in"}
                </button>
                <button onClick={() => play(recording())}>Play</button>
                <button onClick={() => save(recording())}>Save</button>
                <button
                  disabled={transcribing().includes(recording().id)}
                  onClick={() => remove(recording())}
                >
                  Delete
                </button>
              </div>
              <Show when={playing()?.id === recording().id}>
                <audio controls autoplay src={playing()?.address} />
              </Show>
            </li>
          )}
        </For>
      </ul>
      <button onClick={() => picker?.click()}>Add audio file</button>
      <input
        ref={(el) => (picker = el)}
        type="file"
        accept="audio/*"
        hidden
        onChange={(e) => choose(e.currentTarget)}
      />
      <details>
        <summary>Names to expect</summary>
        <textarea
          aria-label="Names and unusual words to expect, one to a line"
          placeholder="Names and unusual words, one to a line"
          rows={4}
          spellcheck={false}
          value={names()}
          onInput={(e) => expect(e.currentTarget.value)}
        />
      </details>
      <p class="hint">
        {props.signedIn
          ? "Recordings are kept in your account."
          : "Recordings stay in this browser until you sign in."}{" "}
        Transcribing one sends it to ElevenLabs. <a href="/privacy">Privacy</a>
      </p>
    </section>
  );
}
