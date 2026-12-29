import { type About, type Recording, Recordings, making, unsent } from "./recordings.js";

const API = "../api/recordings";
/** How long to wait before trying again what couldn't be done, in milliseconds. */
const RETRY = 60_000;

async function call(path: string, init: RequestInit = {}): Promise<Response> {
  const response = await fetch(API + path, init);
  if (response.ok || response.status === 410) return response;
  throw new Error((await response.text()) || `The server answered with ${response.status}.`);
}

/** Only what the account keeps, and not how this browser keeps up with it. */
function aboutOf(recording: Recording): About {
  const { id: _, changed: _c, synced: _s, deleted: _d, ...about } = recording;
  return about;
}

// spec: DIC#recordings-in-an-account
/** Keeps the recordings in this browser and those in the author's account the same. */
export class RecordingSync {
  /** Called when something came of it. */
  onChange: () => void = () => {};

  private work: Promise<void> | undefined;
  private again = false;
  private retry: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly account: () => string | undefined) {}

  /** Uploads and fetches whatever needs it, apart from everything else that goes on. */
  soon(): void {
    clearTimeout(this.retry);
    if (!this.account()) return;
    if (this.work) {
      this.again = true;
      return;
    }
    this.work = navigator.locks
      // Another tab may be at it too.
      .request("ashling-recordings", () => this.all())
      .catch((error: unknown) => {
        console.warn("Recordings couldn't be synced for now.", error);
        this.retry = setTimeout(() => this.soon(), RETRY);
      })
      .then(() => {
        this.work = undefined;
        this.onChange();
        if (this.again) {
          this.again = false;
          this.soon();
        }
      });
  }

  /** The sound of a recording, fetched if it isn't here. */
  async sound(recording: Recording): Promise<Blob> {
    const recordings = await Recordings.all();
    const here = await recordings.sound(recording);
    if (here) return here;
    if (!this.account()) throw new Error("Sign in to your account to get that recording.");
    const response = await call(`/${recording.id}/sound`).catch(() => {
      throw new Error("That recording can't be fetched from your account for now.");
    });
    const sound = new Blob([await response.blob()], { type: recording.type });
    await recordings.addSound(recording.id, sound);
    return sound;
  }

  private async all(): Promise<void> {
    const recordings = await Recordings.all();
    const { account, recordings: theirs } = (await (await call("")).json()) as {
      account: string;
      recordings: Record<string, string | null>;
    };
    const ours = await recordings.everything();
    const known = new Set(ours.map((r) => r.id));
    let trouble: unknown;
    const attempt = async (action: () => Promise<void>) => {
      try {
        await action();
      } catch (error) {
        trouble = error;
      }
    };
    for (const [id, version] of Object.entries(theirs)) {
      if (known.has(id) || version === null) continue;
      // oxlint-disable-next-line no-await-in-loop -- one at a time, to leave room for the rest
      await attempt(async () => {
        const about = (await (await call(`/${id}`)).json()) as About;
        await recordings.keep(
          { ...about, id, synced: { account, version, at: 0 }, changed: 0 },
          0,
          [],
        );
      });
    }
    for (const recording of ours) {
      if (recording.synced && recording.synced.account !== account) continue;
      const version = theirs[recording.id];
      // oxlint-disable-next-line no-await-in-loop -- as above
      await attempt(async () => {
        // One still being made is for when it's finished.
        await navigator.locks.request(making(recording.id), { ifAvailable: true }, async (lock) => {
          if (lock) await this.one(recordings, account, recording.id, version);
        });
      });
    }
    if (trouble) throw trouble;
  }

  private async one(
    recordings: Recordings,
    account: string,
    id: string,
    version: string | null | undefined,
  ): Promise<void> {
    const recording = await recordings.get(id);
    if (!recording) return;
    if (version === null) return recordings.forget(id);
    if (recording.deleted) {
      await call(`/${id}`, { method: "DELETE" });
      return recordings.forget(id);
    }

    if (version !== undefined && !unsent(recording)) {
      if (version === recording.synced?.version) return;
      const about = (await (await call(`/${id}`)).json()) as About;
      const { changed = 0 } = recording;
      await recordings.update(id, (now) =>
        now.changed === recording.changed
          ? { ...about, id, changed, synced: { account, version, at: changed } }
          : now,
      );
      return;
    }

    if (version === undefined) {
      const sound = await recordings.sound(recording);
      if (!sound) return;
      const sent = await call(`/${id}/sound`, { method: "PUT", body: sound });
      if (sent.status === 410) return recordings.forget(id);
    }
    const described = await call(`/${id}`, {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(aboutOf(recording)),
    });
    if (described.status === 410) return recordings.forget(id);
    const { version: now } = (await described.json()) as { version: string };
    const at = recording.changed ?? 0;
    const synced = { account, version: now, at };
    const kept = await recordings.update(id, (r) => ({ ...r, changed: r.changed ?? 0, synced }));
    // Deleted meanwhile.
    if (!kept) this.again = true;
  }
}
