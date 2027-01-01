import { For, Show, createSignal, onSettled } from "solid-js";
import { transcribe } from "../account.js";
import { samplesOf } from "../listening/sound.js";
import { withoutFillers } from "../pkg/ashling_wasm.js";
import { called as titled } from "../RecordingsPanel.js";
import { type Recording, Recordings } from "../recordings.js";
import { AUTO, NONE, type Role, SERVICE, sends } from "./choices.js";
import { called, sizeOf, tidies } from "./models.js";
import { recognition } from "./recognition.js";
import { ChangingProgress, RecognitionProgress } from "./RecognitionProgress.js";

const EVERY = [1, 2, 3, 5, 10];
const WINDOWS = [10, 15, 20, 30];

interface Option {
  value: string;
  name: string;
}

interface Tried {
  by: string;
  took: string;
  text: string;
}

function Choice(props: {
  label: string;
  value: string;
  options: Option[];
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

function Tick(props: { label: string; on: boolean; change: (on: boolean) => void }) {
  return (
    <label>
      <input
        type="checkbox"
        checked={props.on}
        onChange={(e) => props.change(e.currentTarget.checked)}
      />{" "}
      {props.label}
    </label>
  );
}

// spec: DIC#recognition-in-the-browser
/** What recognises speech in this browser, and what is done with it. */
export function DictationSettings(props: { sound: (recording: Recording) => Promise<Blob> }) {
  const {
    choices,
    chosen,
    usual,
    choose,
    models,
    level,
    states,
    speeds,
    recognise,
    look,
    retry,
    clear,
    progress,
    change,
    changing,
    hints,
    live,
    writeLive,
    agreed,
    agree,
    gigabytes,
    prepare,
  } = recognition();
  const [recordings, setRecordings] = createSignal<Recording[]>([]);
  const [trying, setTrying] = createSignal(false);
  const [tried, setTried] = createSignal<Tried[]>([]);
  const [trouble, setTrouble] = createSignal<string>();
  const [which, setWhich] = createSignal<string>();

  const attempt = async (action: () => Promise<void>) => {
    setTrouble(undefined);
    try {
      await action();
    } catch (error) {
      setTrouble(error instanceof Error ? error.message : String(error));
    }
  };

  onSettled(() => {
    void attempt(async () => {
      await look();
      setRecordings(await (await Recordings.all()).list());
    });
  });

  /** What can do something: the editor's pick, a model here, a service, or nothing. */
  const options = (role: Role, others: Option[]): Option[] => {
    const changes = role !== "preview" && role !== "text";
    const here = models()
      .filter((m) => tidies(m) === changes)
      .map((m) => ({
        value: m.name,
        name: `${called(m.name)}, in this browser (${(sizeOf(m) / 1e9).toFixed(1)} GB)`,
      }));
    const all = [...here, ...others];
    const picks = [usual()[role], chosen()[role]];
    for (const name of picks) {
      if (name !== AUTO && !all.some((o) => o.value === name)) {
        all.push({ value: name, name: `${called(name)}, not available` });
      }
    }
    const pick = all.find((o) => o.value === picks[0])?.name ?? "";
    return [{ value: AUTO, name: `Automatic: ${pick}` }, ...all];
  };

  const NOTHING = { value: NONE, name: "Nothing" };
  const ELEVENLABS = { value: SERVICE, name: "ElevenLabs" };
  const COPILOT = { value: SERVICE, name: "GitHub Copilot, if the server has it" };

  const add = (by: string, took: number, text: string) =>
    setTried((all) => [{ by, took: `${(took / 1000).toFixed(1)} s`, text }, ...all]);

  const tryIt = async () => {
    const recording = recordings().find((r) => r.id === which()) ?? recordings()[0];
    if (!recording || !agree()) return;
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
      // It may have gone on with another.
      const name = by === SERVICE ? "ElevenLabs" : called(choices().text);
      add(name, took, text);
      const tidied = await change("tidy", withoutFillers(text));
      if (tidied) add(`${name}, tidied`, tidied.took, tidied.text);
      const reworked = await change("rework", tidied?.text ?? withoutFillers(text));
      if (reworked) add(`${name}, reworked`, reworked.took, reworked.text);
    });
    setTrying(false);
  };

  return (
    <section class="recognition">
      <h2>Dictation</h2>
      <p class="hint">These are for this browser, as they depend on what the device can do.</p>
      <p>
        {sends(choices())
          ? "Sound is sent to ElevenLabs to be recognised."
          : "Speech is recognised in this browser, and the sound isn't sent anywhere for it."}{" "}
        <a href="/privacy">Privacy</a>
      </p>
      <Show when={level().why}>
        {/* spec: DIC#what-is-used-by-default */}
        <p>
          Ashling does less here than it could, as more was too much for this device. {level().why}{" "}
          <button onClick={retry}>Try everything again</button>
        </p>
      </Show>
      <Show when={models().length === 0}>
        <p class="hint">This browser can't run a model itself, or the server doesn't have any.</p>
      </Show>
      <Show when={!agreed()}>
        <p>
          There is {gigabytes()} to download before this works.{" "}
          <button onClick={() => agree() && void prepare()}>Download</button>
        </p>
      </Show>
      <For each={Object.entries(states())} keyed={([name]) => name}>
        {(entry) => (
          <p class="hint" role="status">
            {called(entry()[0])}: {entry()[1]}
          </p>
        )}
      </For>
      <Tick label="Write as I speak" on={live()} change={writeLive} />
      <Choice
        label="While I speak"
        value={chosen().preview}
        options={options("preview", [ELEVENLABS, { value: NONE, name: "Nothing until I pause" }])}
        choose={(preview) => choose({ preview })}
      />
      <Choice
        label="For the text"
        value={chosen().text}
        options={options("text", [ELEVENLABS])}
        choose={(text) => choose({ text })}
      />
      <Show when={sends(choices())}>
        <Tick
          label="Tell ElevenLabs which names to expect"
          on={chosen().hint}
          change={(hint) => choose({ hint })}
        />
      </Show>
      <Show when={choices().text !== SERVICE}>
        <p class="hint">
          What recognises speech here can't be told which names to expect.{" "}
          {choices().tidy !== NONE || choices().rework !== NONE
            ? "They are corrected afterwards, by what you choose below."
            : "Nothing corrects them afterwards, unless you choose something below."}
        </p>
      </Show>
      <Choice
        label="Tidy the text with"
        value={chosen().tidy}
        options={options("tidy", [NOTHING])}
        choose={(tidy) => choose({ tidy })}
      />
      <Show when={choices().tidy !== NONE}>
        <p class="hint">
          Adds quotation marks, corrects your names to expect, and joins sentences cut in two. That
          goes in a layer of its own, and no other word changes.
        </p>
      </Show>
      <Choice
        label="Mark notes and instructions with"
        value={chosen().sort}
        options={options("sort", [COPILOT, NOTHING])}
        choose={(by) => choose({ sort: by })}
      />
      <Show when={choices().sort === SERVICE && choices().text !== SERVICE}>
        <p class="hint">
          What you said is still sent to GitHub Copilot as text, if the server has it. Choose
          something else to keep it in this browser.
        </p>
      </Show>
      <Choice
        label="Rework it with"
        value={chosen().rework}
        options={options("rework", [NOTHING])}
        choose={(rework) => choose({ rework })}
      />
      <Show when={choices().rework !== NONE}>
        <p class="hint">
          For thinking aloud: writes what you said as you might have typed it, with paragraphs and
          without the false starts. This is generative AI, so it can get things wrong. It goes in a
          layer of its own, and what you said stays under it.
        </p>
        <Tick
          label="Rework every recording"
          on={chosen().always}
          change={(always) => choose({ always })}
        />
        <Show when={!chosen().always}>
          <p class="hint">Or press Rework on a recording that's in the text.</p>
        </Show>
      </Show>
      <Show when={models().length > 0}>
        <details>
          <summary>More</summary>
          <Show when={models().some((m) => m.name === choices().preview)}>
            <Choice
              label="Go over what I'm saying every"
              value={String(chosen().every)}
              options={EVERY.map((n) => ({ value: String(n), name: `${n} s` }))}
              choose={(every) => choose({ every: Number(every) })}
            />
            <Choice
              label="Going back at most"
              value={String(chosen().window)}
              options={WINDOWS.map((n) => ({ value: String(n), name: `${n} s` }))}
              choose={(window) => choose({ window: Number(window) })}
            />
          </Show>
          <For each={Object.entries(speeds())} keyed={([what]) => what}>
            {(entry) => (
              <p class="hint">
                Last time, {SPEEDS[entry()[0]]}: {entry()[1]}
              </p>
            )}
          </For>
          <button onClick={() => attempt(clear)}>Delete downloaded models</button>
        </details>
      </Show>
      <Show when={recordings().length > 0}>
        <details>
          <summary>Try it on a recording</summary>
          <Choice
            label="Recording"
            value={which() ?? recordings()[0]!.id}
            options={recordings().map((r) => ({ value: r.id, name: titled(r) }))}
            choose={setWhich}
          />
          <button disabled={trying()} onClick={tryIt}>
            {trying() ? "Trying…" : "Try it"}
          </button>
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
          <For each={tried()}>
            {(attempted) => (
              <label>
                {attempted.by}, {attempted.took}
                <textarea readonly rows={6} value={attempted.text} />
              </label>
            )}
          </For>
        </details>
      </Show>
      <Show when={trouble()}>
        <div class="message" role="alert">
          {trouble()}
        </div>
      </Show>
    </section>
  );
}

const SPEEDS: Record<string, string> = {
  preview: "while speaking",
  text: "for the text",
  tidy: "tidying",
  sort: "finding notes",
  rework: "reworking",
};
