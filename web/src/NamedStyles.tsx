import { For, Show } from "solid-js";
import { classesOf } from "./format.js";
import { FontSelect, LookButtons } from "./LookControls.js";
import type { NamedStyle, Setting } from "./pkg/ashling_wasm.js";

// spec: FMT#named-styles
/** The styles the author defined in a document, to rename, change and remove. */
export function NamedStyles(props: {
  styles: NamedStyle[];
  disabled: boolean;
  define: (style: number, name: string, look: Setting[]) => void;
  remove: (style: NamedStyle) => void;
  add: () => void;
}) {
  return (
    <section class="named-styles">
      <h2>Styles</h2>
      <Show when={props.styles.length === 0}>
        <p class="hint">
          Name a style by what it's for, such as a character's voice or letters, and change how it
          looks everywhere at once.
        </p>
      </Show>
      <ul>
        <For each={props.styles} keyed={(n) => n.style}>
          {(named) => {
            const value = (property: string) =>
              named().look.find((s) => s.setting === property)?.value ?? "";
            const set = (setting: string, to: string) => {
              const others = named().look.filter((s) => s.setting !== setting);
              const look = to ? [...others, { setting, value: to }] : others;
              props.define(named().style, named().name, look);
            };
            return (
              <li>
                <input
                  class={["title", classesOf(named().look)]}
                  aria-label="Style name"
                  disabled={props.disabled}
                  value={named().name}
                  onKeyDown={(e) => {
                    if (e.key !== "Enter") return;
                    // The text is focused by the time the key would do anything.
                    e.preventDefault();
                    e.currentTarget.blur();
                  }}
                  onChange={(e) => {
                    const input = e.currentTarget;
                    if (input.value.trim()) props.define(named().style, input.value, named().look);
                    // What it is now, if that wasn't to be.
                    input.value = named().name;
                  }}
                />
                <div class="look-controls">
                  <LookButtons value={value} disabled={props.disabled} set={set} />
                  <FontSelect value={value("font")} disabled={props.disabled} set={set} />
                  <button
                    class="quiet"
                    disabled={props.disabled}
                    onClick={() => props.remove(named())}
                  >
                    Remove
                  </button>
                </div>
              </li>
            );
          }}
        </For>
      </ul>
      <button disabled={props.disabled} onClick={() => props.add()}>
        Add a style
      </button>
    </section>
  );
}
