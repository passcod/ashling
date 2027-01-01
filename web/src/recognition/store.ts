import type { Model } from "./models.js";

/** Where models are kept in the browser's own files. */
const FOLDER = "models";
/** How many times to go on with a download that broke off, and how long to wait, in milliseconds. */
const TRIES = 5;
const WAIT = 2000;
/** What is said when the browser has no room for a model. */
export const NO_ROOM = "There isn't enough room for it in this browser.";

interface Writer {
  getSize(): number;
  write(bytes: Uint8Array, options: { at: number }): number;
  truncate(size: number): void;
  flush(): void;
  close(): void;
}

/** What only workers can do with a file. */
type Handle = FileSystemFileHandle & { createSyncAccessHandle(): Promise<Writer> };

/** What a model is kept under. */
function keptAs({ name, version }: Model): string {
  return `${name}@${version}`;
}

async function folder(name: string): Promise<FileSystemDirectoryHandle> {
  const root = await navigator.storage.getDirectory();
  const models = await root.getDirectoryHandle(FOLDER, { create: true });
  return models.getDirectoryHandle(name, { create: true });
}

/** Downloads what is missing of a file, going on from where an earlier download broke off. */
async function fill(
  handle: Handle,
  address: string,
  size: number,
  arrived: (bytes: number) => void,
): Promise<void> {
  const writer = await handle.createSyncAccessHandle();
  try {
    let at = writer.getSize();
    if (at > size) {
      writer.truncate(0);
      at = 0;
    }
    arrived(at);
    for (let tried = 0; at < size; tried += 1) {
      const before = at;
      try {
        // oxlint-disable no-await-in-loop -- each goes on from the one before
        const headers: HeadersInit = at > 0 ? { range: `bytes=${at}-` } : {};
        const response = await fetch(address, { headers });
        if (response.status === 401) throw new Refusal("Sign in to download it.");
        if (!response.ok || !response.body) throw new Error(`status ${response.status}`);
        // Not everything that answers can start partway.
        if (response.status !== 206) at = 0;
        const reader = response.body.getReader();
        for (let read; !(read = await reader.read()).done;) {
          writer.write(read.value, { at });
          at += read.value.length;
          arrived(at);
        }
        if (at > size) throw new Refusal("It isn't the size it should be.");
      } catch (error) {
        if (error instanceof Refusal) throw error;
        if (error instanceof DOMException && error.name === "QuotaExceededError") {
          throw new Refusal(NO_ROOM);
        }
        if (at > before) tried = 0;
        if (tried >= TRIES) throw error;
        await new Promise((retry) => setTimeout(retry, WAIT));
        // oxlint-enable no-await-in-loop
      }
    }
    writer.flush();
  } finally {
    writer.close();
  }
}

/** A reason that trying again doesn't help with. */
class Refusal extends Error {}

export type Files = (name: string) => Promise<File>;

// spec: DIC#recognition-in-the-browser
/** The files of a model, downloaded unless they have been already. */
export async function files(
  model: Model,
  base: string,
  arrived: (bytes: number) => void,
): Promise<Files> {
  const kept = await folder(keptAs(model));
  const handles = new Map<string, Handle>();
  let before = 0;
  for (const { name, size } of model.files) {
    const so = before;
    // oxlint-disable no-await-in-loop -- one after the other, the network being what's slow
    const handle = (await kept.getFileHandle(name.replaceAll("/", "_"), {
      create: true,
    })) as Handle;
    if ((await handle.getFile()).size !== size) {
      const address = new URL(`models/${model.name}/${model.version}/${name}`, base).href;
      await fill(handle, address, size, (bytes) => arrived(so + bytes));
    }
    // oxlint-enable no-await-in-loop
    before += size;
    arrived(before);
    handles.set(name, handle);
  }
  return (name) => {
    const handle = handles.get(name);
    if (!handle) throw new Error(`The model has no ${name}.`);
    return handle.getFile();
  };
}

/** A file of the editor's own that is too large to be kept with the rest of it. */
export async function own(address: string): Promise<ArrayBuffer> {
  const cache = await caches.open(FOLDER);
  const cached = await cache.match(address);
  if (cached) return cached.arrayBuffer();
  const response = await fetch(address);
  if (!response.ok) throw new Error(`status ${response.status}`);
  // Only the latest is any use.
  await Promise.all((await cache.keys()).map((old) => cache.delete(old)));
  await cache.put(address, response.clone());
  return response.arrayBuffer();
}

/** How much of a model is yet to be downloaded, in bytes. */
export async function missing(model: Model): Promise<number> {
  const root = await navigator.storage.getDirectory();
  const kept = await root
    .getDirectoryHandle(FOLDER)
    .then((models) => models.getDirectoryHandle(keptAs(model)))
    .catch(() => undefined);
  const left = model.files.map(async ({ name, size }) => {
    const handle = await kept?.getFileHandle(name.replaceAll("/", "_")).catch(() => undefined);
    return size - ((await handle?.getFile())?.size ?? 0);
  });
  return (await Promise.all(left)).reduce((sum, bytes) => sum + bytes, 0);
}

/** Deletes the models in the browser that aren't any of these. */
export async function prune(models: Model[]): Promise<void> {
  const root = await navigator.storage.getDirectory();
  const kept = await root.getDirectoryHandle(FOLDER).catch(() => undefined);
  if (!kept) return;
  const wanted = new Set(models.map(keptAs));
  const { keys } = kept as unknown as { keys: () => AsyncIterable<string> };
  const old: string[] = [];
  for await (const name of keys.call(kept)) if (!wanted.has(name)) old.push(name);
  await Promise.all(old.map((name) => kept.removeEntry(name, { recursive: true })));
}

/** Deletes every model in the browser. */
export async function clear(): Promise<void> {
  await caches.delete(FOLDER);
  const root = await navigator.storage.getDirectory();
  await root.removeEntry(FOLDER, { recursive: true }).catch((error: unknown) => {
    if (!(error instanceof DOMException && error.name === "NotFoundError")) throw error;
  });
}
