/** Filled in by the build: every file of this version of the editor, and a hash of them all. */
declare const EDITOR_FILES: string[];
declare const EDITOR_VERSION: string;

const PREFIX = "ashling-";
const CACHE = PREFIX + EDITOR_VERSION;

const worker = self as unknown as ServiceWorkerGlobalScope;

async function clean(): Promise<void> {
  const old = (await caches.keys()).filter((key) => key.startsWith(PREFIX) && key !== CACHE);
  await Promise.all(old.map((key) => caches.delete(key)));
}

// spec: DOC#working-offline
worker.addEventListener("install", (event) => {
  const files = EDITOR_FILES.map((file) => new Request(file, { cache: "reload" }));
  event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(files)));
});

worker.addEventListener("activate", (event) => {
  event.waitUntil(clean());
});

worker.addEventListener("message", (event) => {
  if (event.data === "switch") void worker.skipWaiting();
});

worker.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method !== "GET" || !request.url.startsWith(worker.registration.scope)) return;
  const answer = async () => {
    const cache = await caches.open(CACHE);
    const cached = await cache.match(request.mode === "navigate" ? "./index.html" : request, {
      ignoreVary: true,
    });
    return cached ?? fetch(request);
  };
  event.respondWith(answer());
});
