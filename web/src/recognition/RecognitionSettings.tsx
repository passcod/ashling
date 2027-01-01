import { For, Show, createSignal, onSettled } from "solid-js";
import { transcribe } from "../account.js";
import { samplesOf } from "../listening/sound.js";
import { withoutFillers } from "../pkg/ashling_wasm.js";
import type { Recording } from "../recordings.js";
import { NONE, SERVICE } from "./choices.js";
import { type Model, sizeOf, takesNames, tidies } from "./models.js";
import type { Recognition } from "./recognition.js";
import { RecognitionProgress, ChangingProgress } from "./RecognitionProgress.js";

const EVERY = [1, 2, 3, 5, 10];
const WINDOWS = [10, 15, 20, 30];

interface Tried {
  by: string;
  took: string;
  text: string;
}

/** Models to choose from, and those chosen that aren't there. */
function here(some: Model[], chosen: string[]) {
  const offered = some.map((m) => ({
    value: m.name,
    name: `${m.name} (here, ${(sizeOf(m) / 1e9).toFixed(1)} GB)`,
  }));
  const missing = chosen.filter(
    (name) => ![SERVICE, NONE, ...offered.map((o) => o.value)].includes(name),
  );
  return [
    ...offered,
    ...[...new Set(missing)].map((name) => ({ value: name, name: `${name}, not available` })),
  ];
}

function Choice(props: {
  label: string;
  value: string;
  options: { value: string; name: string }[];
  choose: (value: string) => void;
}) {
  return (
    <label>
      {props.label}{" "}
      <select value={props.value} onChange={(e) => props.choose(e.currentTarget.value)}>
        <For each={props.options}>
          {(option) => (
            <option value={option.value} selected={option.value === props.value}>
              {option.name}
            </option>
          )}
        </For>
      </select>
    </label>
  );
}

// spec: DIC#recognition-in-the-browser
/** For trying what recognises speech, and how. */
export function RecognitionSettings(props: {
  recognition: Recognition;
  names: string;
  recordings: Recording[];
  called: (recording: Recording) => string;
  sound: (recording: Recording) => Promise<Blob>;
}) {
  const {
    choices,
    choose,
    models,
    states,
    speeds,
    recognise,
    look,
    clear,
    progress,
    change,
    changing,
    hints,
  } = props.recognition;
  const [trying, setTrying] = createSignal(false);
  const [tried, setTried] = createSignal<Tried[]>([]);
  const [trouble, setTrouble] = createSignal<string>();
  const [which, setWhich] = createSignal<string>();

  onSettled(() => void look());

  const recognisers = () => [
    { value: SERVICE, name: "ElevenLabs" },
    ...here(
      models().filter((m) => !tidies(m)),
      [choices().preview, choices().text],
    ),
  ];

  const untold = () =>
    [...new Set([choices().preview, choices().text])].filter((name) => !takesNames(name));

  const attempt = async (action: () => Promise<void>) => {
    setTrouble(undefined);
    try {
      await action();
    } catch (error) {
      setTrouble(error instanceof Error ? error.message : String(error));
    }
  };

  const add = (by: string, took: number, text: string) =>
    setTried((all) => [{ by, took: `${(took / 1000).toFixed(1)} s`, text }, ...all]);

  const tryIt = async () => {
    const recording = props.recordings.find((r) => r.id === which()) ?? props.recordings[0];
    if (!recording) return;
    setTrying(true);
    await attempt(async () => {
      const by = choices().text;
      const sound = await props.sound(recording);
      let [text, took] = ["", 0];
      if (by === SERVICE) {
        const began = performance.now();
        text = await transcribe(sound, hints());
        took = performance.now() - began;
      } else {
        const heard = await recognise(by, await samplesOf(sound), false);
        [text, took] = [heard?.text ?? "", heard?.took ?? 0];
      }
      const name = by === SERVICE ? "ElevenLabs" : by;
      add(name, took, text);
      const tidied = await change("tidy", withoutFillers(text));
      if (tidied) add(`${name}, tidied`, tidied.took, tidied.text);
      const reworked = await change("rework", tidied?.text ?? withoutFillers(text));
      if (reworked) add(`${name}, reworked`, reworked.took, reworked.text);
    });
    setTrying(false);
  };

  return (
    <details class="recognition">
      <summary>Speech recognition (experimental)</summary>
      <Choice
        label="While I speak"
        value={choices().preview}
        options={[...recognisers(), { value: NONE, name: "Nothing until I pause" }]}
        choose={(preview) => choose({ preview })}
      />
      <Choice
        label="For the text"
        value={choices().text}
        options={recognisers()}
        choose={(text) => choose({ text })}
      />
      <Choice
        label="Tidy the text with"
        value={choices().tidy}
        options={[
          { value: NONE, name: "Nothing" },
          ...here(models().filter(tidies), [choices().tidy]),
        ]}
        choose={(by) => choose({ tidy: by })}
      />
      <Show when={choices().tidy !== NONE}>
        <p class="hint">
          Adds quotation marks, corrects your names to expect, and joins sentences cut in two. That
          goes in a layer of its own, and no other word changes.
        </p>
      </Show>
      <Show when={models().some((m) => m.name === choices().preview)}>
        <Choice
          label="Go over it every"
          value={String(choices().every)}
          options={EVERY.map((n) => ({ value: String(n), name: `${n} s` }))}
          choose={(every) => choose({ every: Number(every) })}
        />
        <Choice
          label="Going back at most"
          value={String(choices().window)}
          options={WINDOWS.map((n) => ({ value: String(n), name: `${n} s` }))}
          choose={(window) => choose({ window: Number(window) })}
        />
      </Show>
      <Choice
        label="Mark notes and instructions with"
        value={choices().sort}
        options={[
          { value: SERVICE, name: "GitHub Copilot, if the server has it" },
          ...here(models().filter(tidies), [choices().sort]),
          { value: NONE, name: "Nothing" },
        ]}
        choose={(by) => choose({ sort: by })}
      />
      <Show when={choices().sort === SERVICE && choices().text !== SERVICE}>
        <p class="hint">
          What you said is still sent to GitHub Copilot as text, if the server has it. Choose a
          model here to keep it in this browser.
        </p>
      </Show>
      <Choice
        label="Rework it with"
        value={choices().rework}
        options={[
          { value: NONE, name: "Nothing" },
          ...here(models().filter(tidies), [choices().rework]),
        ]}
        choose={(by) => choose({ rework: by })}
      />
      <Show when={choices().rework !== NONE}>
        <p class="hint">
          For thinking aloud: writes what you said as you might have typed it, with paragraphs and
          without the false starts. This is generative AI, so it can get things wrong. It goes in a
          layer of its own, and what you said stays under it.
        </p>
        <label>
          <input
            type="checkbox"
            checked={choices().always}
            onChange={(e) => choose({ always: e.currentTarget.checked })}
          />{" "}
          Rework every recording
        </label>
        <Show when={!choices().always}>
          <p class="hint">Or press Rework on a recording that's in the text.</p>
        </Show>
      </Show>
      <label>
        <input
          type="checkbox"
          checked={choices().hint}
          onChange={(e) => choose({ hint: e.currentTarget.checked })}
        />{" "}
        Tell the speech models which names to expect
      </label>
      <Show when={!choices().hint && choices().tidy === NONE && choices().rework === NONE}>
        <p class="hint">
          Nothing uses your names to expect then. Tidying and reworking do, if you choose them.
        </p>
      </Show>
      <For each={choices().hint ? untold() : []}>
        {(name) => <p class="hint">{name} can't be told which names to expect.</p>}
      </For>
      <Show when={models().length === 0}>
        <p class="hint">This browser can't run a model itself, or the server doesn't have any.</p>
      </Show>
      <For each={Object.entries(states())}>
        {(entry) => (
          <p class="hint" role="status">
            {entry[0]}: {entry[1]}
          </p>
        )}
      </For>
      <Show when={speeds()["preview"]}>
        <p class="hint">Last time while speaking: {speeds()["preview"]}</p>
      </Show>
      <Show when={speeds()["text"]}>
        <p class="hint">Last time for the text: {speeds()["text"]}</p>
      </Show>
      <Show when={speeds()["tidy"]}>
        <p class="hint">Last time tidying: {speeds()["tidy"]}</p>
      </Show>
      <Show when={speeds()["sort"]}>
        <p class="hint">Last time finding notes: {speeds()["sort"]}</p>
      </Show>
      <Show when={speeds()["rework"]}>
        <p class="hint">Last time reworking: {speeds()["rework"]}</p>
      </Show>
      <Show when={props.recordings.length > 0}>
        <Choice
          label="Try on"
          value={which() ?? props.recordings[0]!.id}
          options={props.recordings.map((r) => ({ value: r.id, name: props.called(r) }))}
          choose={setWhich}
        />
        <button disabled={trying()} onClick={tryIt}>
          {trying() ? "Trying…" : "Try it"}
        </button>
      </Show>
      <Show when={trying() ? progress() : undefined}>
        {(going) => (
          <>
            <RecognitionProgress progress={going()} />
            <textarea aria-label="Heard so far" readonly rows={6} value={going().text} />
          </>
        )}
      </Show>
      <Show when={trying() ? changing() : undefined}>
        {(going) => <ChangingProgress how={going().how} share={going().share} />}
      </Show>
      <Show when={models().length > 0}>
        <button onClick={() => attempt(clear)}>Delete downloaded models</button>
      </Show>
      <Show when={trouble()}>
        <div class="message" role="alert">
          {trouble()}
        </div>
      </Show>
      <For each={tried()}>
        {(attempted) => (
          <label>
            {attempted.by}, {attempted.took}
            <textarea readonly rows={6} value={attempted.text} />
          </label>
        )}
      </For>
    </details>
  );
}
