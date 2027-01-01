import { For, Show, createSignal, onSettled } from "solid-js";
import type { Dictation } from "./dictation.js";
import { download, fileName } from "./files.js";
import { lasting } from "./lasting.js";
import { NONE, SERVICE, sends } from "./recognition/choices.js";
import {
  ChangingProgress,
  GettingReady,
  RecognitionProgress,
} from "./recognition/RecognitionProgress.js";
import { type Recording, partial, unsent } from "./recordings.js";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function called(recording: Recording): string {
  return recording.name || when.format(recording.at);
}

function extension(type: string): string {
  if (type.includes("mp4")) return "m4a";
  return type.includes("ogg") ? "ogg" : "webm";
}

// spec: DIC#recording
export function RecordingBar(props: { dictation: Dictation; signedIn: boolean }) {
  const { recorder, message, trouble, transcribing, time, stop } = props.dictation;
  const { asking, answered, writing, record, recognition } = props.dictation;
  // spec: DIC#reworking-with-a-model
  const reworks = () => {
    const { rework, always } = recognition.choices();
    return always && rework !== NONE;
  };
  const answer = (wanted: boolean) => {
    recognition.writeLive(wanted);
    if (wanted) recognition.allow();
    answered();
    // The microphone can only be asked for from here, as the click is what allows it.
    void record();
  };
  return (
    <>
      <Show when={asking()}>
        <div class="preview-banner" role="group" aria-label="Before you record">
          <span>
            Ashling can write what you say as you speak.{" "}
            {sends(recognition.choices())
              ? "The sound is then sent to ElevenLabs while you record."
              : "The sound is recognised in this browser."}{" "}
            {recognition.agreed()
              ? ""
              : `It has to download ${recognition.gigabytes()} for that first, once. `}
            {reworks() ? "Generative AI then reworks it, in a layer you can turn off. " : ""}
            <a href="/privacy">Privacy</a>
          </span>
          <button onClick={() => answer(true)}>Write as I speak</button>
          <button onClick={() => answer(false)}>Only record</button>
        </div>
      </Show>
      <Show when={recorder()}>
        <div class="preview-banner recording-bar">
          <i class="light" aria-hidden="true" />
          <span>
            Recording <b role="timer">{lasting(time())}</b>
          </span>
          <Show when={props.signedIn && !writing()}>
            <button onClick={() => stop(true)}>Stop and transcribe</button>
          </Show>
          <button onClick={() => stop(false)}>
            {props.signedIn && !writing() ? "Just stop" : "Stop"}
          </button>
        </div>
      </Show>
      <Show when={recorder() || transcribing().length > 0}>
        <GettingReady states={recognition.states()} />
      </Show>
      <Show when={transcribing().length > 0}>
        <div class="preview-banner" role="status">
          <span>
            {recognition.changing()?.how === "rework" ? "Reworking" : "Transcribing"}… You can keep
            writing or recording.
          </span>
          <Show when={recognition.progress()}>
            {(going) => <RecognitionProgress progress={going()} />}
          </Show>
          <Show when={recognition.changing()}>
            {(going) => <ChangingProgress how={going().how} share={going().share} />}
          </Show>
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
  const { kept, attempt, write, rework, add, sound, transcribing } = props.dictation;
  const { recognition } = props.dictation;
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
                    partial(recording()) ? "partly in the text" : "",
                    recording().placed && !partial(recording()) ? "in the text" : "",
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
                  onClick={() => write(recording(), recording().placed && !partial(recording()))}
                >
                  {partial(recording())
                    ? "Put in the rest"
                    : recording().transcript === undefined || recording().through !== undefined
                      ? "Transcribe"
                      : recording().placed
                        ? "Put in again"
                        : "Put in"}
                </button>
                <Show
                  when={
                    recognition.choices().rework !== NONE &&
                    recording().placed &&
                    !partial(recording())
                  }
                >
                  <button
                    disabled={props.blocked || transcribing().includes(recording().id)}
                    title="Changes it to what you'd have typed, in a layer of its own"
                    onClick={() => rework(recording())}
                  >
                    Rework
                  </button>
                </Show>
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
          value={recognition.names()}
          onInput={(e) => recognition.expect(e.currentTarget.value)}
        />
      </details>
      <p class="hint">
        {props.signedIn
          ? "Recordings are kept in your account."
          : "Recordings stay in this browser until you sign in."}{" "}
        {recognition.choices().text === SERVICE
          ? "Transcribing one sends it to ElevenLabs, and so does writing as you speak."
          : sends(recognition.choices())
            ? "Writing as you speak sends the sound to ElevenLabs."
            : "They are transcribed in this browser."}{" "}
        <Show when={props.signedIn}>
          <a href="#account">Dictation settings</a>{" "}
        </Show>
        <a href="/privacy">Privacy</a>
      </p>
    </section>
  );
}
