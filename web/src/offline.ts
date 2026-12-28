/**
 * Keeps the editor on this device so that it opens without a connection. Calls `ready` when a newer
 * version is waiting, with what switches to it.
 */
// spec: DOC#working-offline
export async function keepOffline(ready: (switchOver: () => void) => void): Promise<void> {
  if (!import.meta.env.PROD || !("serviceWorker" in navigator)) return;
  const { serviceWorker } = navigator;
  const registration = await serviceWorker.register("./sw.js", { updateViaCache: "none" });

  const offer = (waiting: ServiceWorker) => {
    // With nothing in control yet, this is the first version rather than a newer one.
    if (!serviceWorker.controller) return;
    ready(() => {
      serviceWorker.addEventListener("controllerchange", () => location.reload(), { once: true });
      // oxlint-disable-next-line unicorn/require-post-message-target-origin -- workers have no target origin
      waiting.postMessage("switch");
    });
  };
  const watch = (worker: ServiceWorker) =>
    worker.addEventListener("statechange", () => {
      if (worker.state === "installed") offer(worker);
    });

  if (registration.waiting) offer(registration.waiting);
  if (registration.installing) watch(registration.installing);
  registration.addEventListener("updatefound", () => {
    if (registration.installing) watch(registration.installing);
  });
}
