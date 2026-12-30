import { For, Show } from "solid-js";
import { colour } from "./colour.js";
import { STYLE, headingOf, valueOf, type Chosen } from "./format.js";
import { FontSelect, LookButtons, stay } from "./LookControls.js";
import type { LayerId, LayerView, View } from "./pkg/ashling_wasm.js";

/** Stands for a style that isn't named yet. */
const NEW = "new";

// spec: FMT#formatting-of-text
export function FormatBar(props: {
  view: View;
  selection: { from: number; to: number };
  /** What was chosen for what is typed next. */
  chosen: Chosen;
  disabled: boolean;
  format: (property: string, value: string) => void;
  heading: (value: string) => void;
  sceneBreak: () => void;
  /** Makes a style of how the selection looks. */
  nameStyle: () => void;
  /** The classification layers it can be taken out of. */
  classifying: LayerView[];
  unclassify: (layer: LayerId) => void;
}) {
  const value = (property: string) => valueOf(props.view, props.selection, props.chosen, property);

  return (
    <div class="format-bar" role="toolbar" aria-label="Formatting">
      <select
        aria-label="Kind of paragraph"
        disabled={props.disabled}
        value={headingOf(props.view, props.selection)}
        onChange={(e) => props.heading(e.currentTarget.value)}
      >
        <option value="">Text</option>
        <option value="1">Chapter</option>
        <option value="2">Section</option>
      </select>
      <select
        aria-label="Style"
        disabled={props.disabled}
        value={value(STYLE)}
        onChange={(e) => {
          const select = e.currentTarget;
          if (select.value !== NEW) return props.format(STYLE, select.value);
          select.value = value(STYLE);
          props.nameStyle();
        }}
      >
        <option value="">No style</option>
        <For each={props.view.styles} keyed={(n) => n.style}>
          {(named) => <option value={String(named().style)}>{named().name}</option>}
        </For>
        <option value={NEW}>New style…</option>
      </select>
      <LookButtons value={value} disabled={props.disabled} set={props.format} />
      <FontSelect value={value("font")} disabled={props.disabled} set={props.format} />
      <button
        disabled={props.disabled}
        onPointerDown={stay}
        onMouseDown={stay}
        onClick={() => props.sceneBreak()}
      >
        Scene break
      </button>
      <Show when={props.classifying.length > 0}>
        <div class="classifying">
          <For each={props.classifying} keyed={(l) => l.id}>
            {(layer) => (
              <button
                class="unclassify"
                style={{ "--c": colour(layer().id) }}
                disabled={props.disabled}
                onPointerDown={stay}
                onMouseDown={stay}
                onClick={() => props.unclassify(layer().id)}
              >
                Unclassify {layer().label}
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
