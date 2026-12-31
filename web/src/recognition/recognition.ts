import { createSignal } from "solid-js";
import { type Aside, sentences, withoutFillers } from "../pkg/ashling_wasm.js";
import { BEFORE } from "../tidying/sorting.js";
import { type Choices, NONE, SERVICE, needed, recall, remember } from "./choices.js";
import { type Model, type Progress, type Transcribed, sizeOf } from "./models.js";
import { available, change, clear, keep, load, sort, transcribe } from "./recogniser.js";

type Change = "tidy" | "rework";

export type Recognition = ReturnType<typeof createRecognition>;

function why(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Where each sentence starts and ends, in characters. */
function placesOf(text: string): [number, number][] {
  const ends = sentences(text);
  return Array.from({ length: ends.length / 2 }, (_, i) => [ends[2 * i]!, ends[2 * i + 1]!]);
}

/** A sentence without its fillers, if there's anything else in it. */
function clean(letters: string[], [from, to]: [number, number]): string {
  const sentence = letters.slice(from, to).join("");
  return withoutFillers(sentence) || sentence;
}

function megabytes(bytes: number): string {
  return `${Math.round(bytes / 1e6)} MB`;
}

// spec: DIC#recognition-in-the-browser
/** What recognises speech, and the models for doing so in the browser. */
export function createRecognition(names: () => string) {
  const [choices, setChoices] = createSignal<Choices>(recall());
  const [models, setModels] = createSignal<Model[]>([]);
  /** What there is to say about each model. */
  const [states, setStates] = createSignal<Record<string, string>>({});
  /** How long each kind of recognition last took, for each second of sound. */
  const [speeds, setSpeeds] = createSignal<Record<string, string>>({});

  /** How far recognising for the text is, while it's going on. */
  const [progress, setProgress] = createSignal<Progress>();

  /** What is being done to what was recognised, and how much of it is done, from 0 to 1. */
  const [changing, setChanging] = createSignal<{ how: Change | "sort"; share: number }>();

  /** The names to expect, for what recognises speech, if it's to be told them. */
  const hints = () => (choices().hint ? names() : "");

  const say = (name: string, state: string) =>
    setStates((others) => ({ ...others, [name]: state }));

  const find = async (name: string): Promise<Model> => {
    let all = models();
    if (all.length === 0) {
      all = await available();
      setModels(all);
    }
    const model = all.find((m) => m.name === name);
    if (!model) throw new Error(`This browser can't use ${name}, or the server doesn't have it.`);
    return model;
  };

  const getReady = async (name: string): Promise<Model> => {
    const model = await find(name);
    if (states()[name] === "Ready") return model;
    say(name, "Loading…");
    try {
      await load(
        model,
        (bytes) => {
          const size = sizeOf(model);
          say(
            name,
            bytes < size ? `Downloaded ${megabytes(bytes)} of ${megabytes(size)}` : "Loading…",
          );
        },
        (part, parts) => say(name, `Loading, part ${part} of ${parts}`),
      );
    } catch (error) {
      say(name, why(error));
      throw error;
    }
    say(name, "Ready");
    return model;
  };

  return {
    choices,
    models,
    states,
    speeds,
    progress,
    changing,
    hints,

    async look(): Promise<void> {
      setModels(await available());
    },

    choose(changed: Partial<Choices>): void {
      const now = { ...choices(), ...changed };
      setChoices(now);
      remember(now);
      const wanted = needed(now);
      setStates((all) =>
        Object.fromEntries(Object.entries(all).filter(([n]) => wanted.includes(n))),
      );
      void (async () => {
        await keep(wanted);
        await Promise.all(wanted.map(getReady));
      })().catch((error: unknown) => console.warn("A model can't be used.", error));
    },

    /** Recognises sound at 16 kHz, or returns nothing for a preview that something else came before. */
    async recognise(
      name: string,
      sound: Int16Array<ArrayBuffer>,
      preview: boolean,
    ): Promise<Transcribed | undefined> {
      const model = await getReady(name);
      let heard: Transcribed | undefined;
      try {
        heard = await transcribe(model, sound, hints(), preview, setProgress);
      } finally {
        if (!preview) setProgress(undefined);
      }
      if (heard) {
        const [took, length] = [heard.took / 1000, heard.length / 1000];
        const speed = `${took.toFixed(1)} s for ${length.toFixed(1)} s of sound`;
        setSpeeds((others) => ({ ...others, [preview ? "preview" : "text"]: speed }));
      }
      return heard;
    },

    // spec: DIC#tidying-with-a-model
    // spec: DIC#reworking-with-a-model
    /** Tidies or reworks what was recognised, if a model was chosen for that. */
    async change(how: Change, text: string): Promise<Transcribed | undefined> {
      const name = choices()[how];
      if (name === NONE || !text) return undefined;
      const model = await getReady(name);
      setChanging({ how, share: 0 });
      try {
        const changed = await change(how, model, text, names(), (share) =>
          setChanging({ how, share }),
        );
        const speed = `${(changed.took / 1000).toFixed(1)} s for ${text.length} characters`;
        setSpeeds((others) => ({ ...others, [how]: speed }));
        return changed;
      } finally {
        setChanging(undefined);
      }
    },

    // spec: DIC#what-isnt-the-text
    /**
     * Finds what isn't meant for the text in what was said, after `before`, with the model chosen
     * for that.
     */
    async sort(said: string, before: string): Promise<Aside[]> {
      const name = choices().sort;
      if (name === SERVICE || name === NONE) throw new Error("No model was chosen for that.");
      const model = await getReady(name);
      const letters = [...said];
      const places = placesOf(said);
      const told = [...before];
      const earlier = placesOf(before).slice(-BEFORE);
      const all = [...earlier.map((p) => clean(told, p)), ...places.map((p) => clean(letters, p))];
      setChanging({ how: "sort", share: 0 });
      try {
        const { kinds = [], took } = await sort(model, all, earlier.length, (share) =>
          setChanging({ how: "sort", share }),
        );
        const speed = `${(took / 1000).toFixed(1)} s for ${places.length} sentences`;
        setSpeeds((others) => ({ ...others, sort: speed }));
        return places.flatMap(([from, to], i) => {
          const kind = kinds[i];
          return kind ? [{ from, to, kind }] : [];
        });
      } finally {
        setChanging(undefined);
      }
    },

    async clear(): Promise<void> {
      await clear();
      setStates({});
    },
  };
}
