import { createSignal } from "solid-js";
import { type Aside, sentences, withoutFillers } from "../pkg/ashling_wasm.js";
import { BEFORE } from "../tidying/sorting.js";
import {
  AUTO,
  type Choices,
  type Chosen,
  NONE,
  ROLES,
  SERVICE,
  SERVICES,
  needed,
  recall,
  remember,
  resolve,
  sends,
} from "./choices.js";
import { type Level, atWork, crashed, forgetLevel, recallLevel, rememberLevel } from "./device.js";
import { type Model, type Progress, type Transcribed, called, sizeOf } from "./models.js";
import {
  available,
  change,
  clear,
  keep,
  load,
  noRoom,
  restart,
  sort,
  transcribe,
} from "./recogniser.js";
import { missing } from "./store.js";

type Change = "tidy" | "rework";

/** Where the names to expect are kept in this browser. */
const NAMES = "ashling-names";
/** Whether to write what is said while recording, once that has been answered. */
const LIVE = "ashling-live";
/** The answers to that. The last is a yes to it being recognised in the browser, and only there. */
const YES = "yes";
const NO = "no";
const HERE = "here";
/** Whether the author agreed to models being downloaded. */
const DOWNLOAD = "ashling-download";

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

interface State {
  chosen: Chosen;
  models: Model[];
  level: Level;
  /** How much of each model is yet to be downloaded, in bytes. */
  missing: Record<string, number>;
  agreed: boolean;
}

// spec: DIC#recognition-in-the-browser
/** What recognises speech, and the models for doing so in the browser. */
function createRecognition() {
  const [names, setNames] = createSignal(localStorage.getItem(NAMES) ?? "");
  const [live, setLive] = createSignal([YES, HERE].includes(localStorage.getItem(LIVE) ?? ""));
  /** What there is to say about each model. */
  const [states, setStates] = createSignal<Record<string, string>>({});
  /** How long each kind of recognition last took, for each second of sound. */
  const [speeds, setSpeeds] = createSignal<Record<string, string>>({});
  /** How far recognising for the text is, while it's going on. */
  const [progress, setProgress] = createSignal<Progress>();
  /** What is being done to what was recognised, and how much of it is done, from 0 to 1. */
  const [changing, setChanging] = createSignal<{ how: Change | "sort"; share: number }>();

  let state: State = {
    chosen: recall(),
    models: [],
    missing: {},
    level: recallLevel(),
    agreed: localStorage.getItem(DOWNLOAD) !== null,
  };
  // What is shown follows this one. What is done goes by `state`, which is never behind.
  const [shown, setShown] = createSignal(state);
  const become = (changed: Partial<State>) => {
    state = { ...state, ...changed };
    setShown(state);
  };
  const choices = (): Choices => {
    shown();
    return resolve(state.chosen, state.models, state.level.level);
  };

  /** Models that are ready, or are being made so. */
  const ready = new Map<string, Promise<Model>>();

  const say = (name: string, what: string) => setStates((others) => ({ ...others, [name]: what }));

  /** Lets go of the models that aren't needed any more. */
  const settle = async () => {
    const wanted = needed(choices());
    for (const name of ready.keys()) if (!wanted.includes(name)) ready.delete(name);
    setStates((all) => Object.fromEntries(Object.entries(all).filter(([n]) => wanted.includes(n))));
    await keep(wanted);
  };

  // spec: DIC#what-is-used-by-default
  /** Does less from now on, as `name` was too much for this device, unless that was seen to since. */
  const less = (name: string, from: Level, reason: string): void => {
    const now = choices();
    const ours = ROLES.some((role) => state.chosen[role] === AUTO && now[role] === name);
    if (!ours || state.level !== from || from.level >= SERVICES) return;
    const level = { level: from.level + 1, why: `${called(name)} failed: ${reason}` };
    rememberLevel(level);
    become({ level });
    // Nothing else can be relied on after that either, and its memory is only sure to be free then.
    ready.clear();
    setStates({});
    restart();
  };

  let looked: Promise<void> | undefined;
  /** Finds out what there is to use. */
  const look = (): Promise<void> => {
    looked ??= (async () => {
      if ((await crashed()) && state.level.level < SERVICES) {
        const level = {
          level: state.level.level + 1,
          why: "The browser closed the page while a model was at work.",
        };
        rememberLevel(level);
        become({ level });
      }
      const models = await available();
      const left = await Promise.all(
        models.map(async (m) => [m.name, await missing(m).catch(() => sizeOf(m))] as const),
      );
      become({ models, missing: Object.fromEntries(left) });
      if (models.length === 0) looked = undefined;
    })();
    return looked;
  };

  const begin = async (name: string): Promise<Model> => {
    await look();
    const model = state.models.find((m) => m.name === name);
    if (!model) {
      throw new Error(`This browser can't use ${called(name)}, or the server doesn't have it.`);
    }
    const from = state.level;
    let done: (() => void) | undefined;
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
        (part, parts) => {
          // It's all here, so what goes wrong from now on is for want of memory or the like.
          done ??= atWork();
          if (state.missing[name]) become({ missing: { ...state.missing, [name]: 0 } });
          say(name, `Loading, part ${part} of ${parts}`);
        },
      );
    } catch (error) {
      if (done || noRoom(error)) less(name, from, why(error));
      if (state.level === from) say(name, why(error));
      throw error;
    } finally {
      done?.();
    }
    say(name, "Ready");
    return model;
  };

  const getReady = (name: string): Promise<Model> => {
    let model = ready.get(name);
    if (!model) {
      model = begin(name);
      ready.set(name, model);
      const mine = model;
      model.catch(() => ready.get(name) === mine && ready.delete(name));
    }
    return model;
  };

  const use = async <T>(name: string, action: (model: Model) => Promise<T>): Promise<T> => {
    const model = await getReady(name);
    const from = state.level;
    const done = atWork();
    try {
      return await action(model);
    } catch (error) {
      less(name, from, why(error));
      throw error;
    } finally {
      done();
    }
  };

  // spec: DIC#tidying-with-a-model
  /** Gets a model ready for changing a text, which doesn't wait for a download. */
  const soon = async (name: string): Promise<void> => {
    const model = getReady(name);
    if (state.missing[name]) {
      model.catch(() => {});
      throw new Error(`${called(name)} is still being downloaded.`);
    }
    await model;
  };

  /** How much there is left to download for what was chosen, in bytes. */
  const size = (): number =>
    needed(choices()).reduce((sum, name) => sum + (state.missing[name] ?? 0), 0);
  const gigabytes = () => `${(size() / 1e9).toFixed(1)} GB`;

  /** Whether nothing has to be agreed to before using what was chosen. */
  const agreed = (): boolean => {
    shown();
    return state.agreed || size() === 0;
  };
  /** Settles that models can be downloaded. */
  const allow = () => {
    if (size() === 0) return;
    localStorage.setItem(DOWNLOAD, YES);
    become({ agreed: true });
  };

  /** Starts getting everything ready, the first needed first. */
  const prepare = async (): Promise<void> => {
    if (!agreed()) return;
    await settle();
    await Promise.allSettled(needed(choices()).map(getReady));
  };

  /** Recognises sound at 16 kHz, or returns nothing for a preview that something else came before. */
  const recognise = async (
    name: string,
    sound: Int16Array<ArrayBuffer>,
    preview: boolean,
  ): Promise<Transcribed | undefined> => {
    const from = state.level;
    let heard: Transcribed | undefined;
    try {
      heard = await use(name, (model) => transcribe(model, sound, preview, setProgress));
    } catch (error) {
      // spec: DIC#what-is-used-by-default
      const { text } = choices();
      if (preview || state.level === from || text === SERVICE) throw error;
      return await recognise(text, sound, false);
    } finally {
      if (!preview) setProgress(undefined);
    }
    if (heard) {
      const [took, length] = [heard.took / 1000, heard.length / 1000];
      const speed = `${took.toFixed(1)} s for ${length.toFixed(1)} s of sound`;
      setSpeeds((others) => ({ ...others, [preview ? "preview" : "text"]: speed }));
    }
    return heard;
  };

  return {
    /** What is used. */
    choices,
    /** What was chosen, which can be to leave it to the editor. */
    chosen: () => shown().chosen,
    /** What would be used if it was all left to the editor. */
    usual: (): Choices => {
      const { models, level } = shown();
      return resolve({ ...state.chosen, ...AUTOMATIC }, models, level.level);
    },
    models: () => shown().models,
    level: () => shown().level,
    states,
    speeds,
    progress,
    changing,
    names,
    live,
    agreed,
    allow,
    gigabytes,
    look,
    prepare,
    recognise,

    /** The names to expect, for the service, if it's to be told them. */
    hints: () => (state.chosen.hint ? names() : ""),

    expect(to: string): void {
      setNames(to);
      localStorage.setItem(NAMES, to);
    },

    // spec: DIC#writing-while-recording
    /** Whether to ask about writing what is said while recording, before doing so. */
    unanswered(): boolean {
      const answer = localStorage.getItem(LIVE);
      if (answer === NO) return false;
      return answer === null || (answer === HERE && sends(choices())) || !agreed();
    },

    /** Settles that. */
    writeLive(wanted: boolean): void {
      setLive(wanted);
      const yes = sends(choices()) ? YES : HERE;
      localStorage.setItem(LIVE, wanted ? yes : NO);
    },

    /** Whether sound can go to the service without the author asking for that recording. */
    maySend: () => localStorage.getItem(LIVE) === YES,

    /** Asks whether to download what is needed, unless that was agreed to. */
    agree(): boolean {
      if (agreed()) return true;
      const yes = confirm(
        `Ashling does this in your browser, so that what you say isn't sent anywhere. It has to download ${gigabytes()} for that first, once. Download it now?`,
      );
      if (yes) allow();
      return yes;
    },

    choose(changed: Partial<Chosen>): void {
      become({ chosen: { ...state.chosen, ...changed } });
      remember(state.chosen);
      void settle().then(prepare);
    },

    /** Tries all of it again, after doing less. */
    retry(): void {
      become({ level: forgetLevel() });
      void prepare();
    },

    // spec: DIC#tidying-with-a-model
    // spec: DIC#reworking-with-a-model
    /** Tidies or reworks what was recognised, if there's a model for that. */
    async change(how: Change, text: string): Promise<Transcribed | undefined> {
      const name = choices()[how];
      if (name === NONE || !text || !agreed()) return undefined;
      await soon(name);
      setChanging({ how, share: 0 });
      try {
        const changed = await use(name, (model) =>
          change(how, model, text, names(), (share) => setChanging({ how, share })),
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
     * Finds what isn't meant for the text in what was said, after `before`, with the model for that,
     * if it may be downloaded.
     */
    async sort(said: string, before: string): Promise<Aside[] | undefined> {
      const name = choices().sort;
      if (name === SERVICE || name === NONE) throw new Error("No model was chosen for that.");
      if (!agreed()) return undefined;
      await soon(name);
      const letters = [...said];
      const places = placesOf(said);
      const told = [...before];
      const earlier = placesOf(before).slice(-BEFORE);
      const all = [...earlier.map((p) => clean(told, p)), ...places.map((p) => clean(letters, p))];
      setChanging({ how: "sort", share: 0 });
      try {
        const { kinds = [], took } = await use(name, (model) =>
          sort(model, all, earlier.length, (share) => setChanging({ how: "sort", share })),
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
      ready.clear();
      await clear();
      localStorage.removeItem(DOWNLOAD);
      const all = state.models.map((m) => [m.name, sizeOf(m)] as const);
      become({ agreed: false, missing: Object.fromEntries(all) });
      setStates({});
    },
  };
}

const AUTOMATIC = { preview: AUTO, text: AUTO, tidy: AUTO, sort: AUTO, rework: AUTO };

let one: Recognition | undefined;

/** The same for every page, as there's only one device to do it on. */
export function recognition(): Recognition {
  one ??= createRecognition();
  return one;
}
