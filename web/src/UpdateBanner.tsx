import { Show, createSignal } from "solid-js";
import { keepOffline } from "./offline.js";

const [newer, setNewer] = createSignal<{ switchOver: () => void }>();

export function watchForUpdates(): void {
  void keepOffline((switchOver) => setNewer({ switchOver }));
}

// spec: DOC#working-offline
export function UpdateBanner() {
  return (
    <Show when={newer()}>
      <div class="update-banner" role="status">
        <span>A newer version of Ashling is ready.</span>
        <button onClick={() => newer()?.switchOver()}>Reload</button>
      </div>
    </Show>
  );
}
