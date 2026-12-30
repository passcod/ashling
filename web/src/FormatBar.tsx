import { For } from "solid-js";
import { headingOf, valueOf, type Chosen } from "./format.js";
import type { View } from "./pkg/ashling_wasm.js";

const BUTTONS = [
  { property: "weight", value: "bold", label: "B", name: "Bold" },
  { property: "slant", value: "italic", label: "I", name: "Italic" },
  { property: "underline", value: "single", label: "U", name: "Underline" },
  { property: "strike", value: "single", label: "S", name: "Strikethrough" },
  { property: "caps", value: "small", label: "Aa", name: "Small capitals" },
];

/** Keeps the cursor in the text, and with it the keyboard on a phone. */
function stay(event: Event): void {
  event.preventDefault();
}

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
}) {
  const value = (property: string) =>
    props.chosen[property] ??
    valueOf(props.view.text, props.view.styled, props.selection, property);

  return (
    <div class="format-bar" role="toolbar" aria-label="Formatting">
      <select
        aria-label="Kind of paragraph"
        disabled={props.disabled}
        value={headingOf(props.view.text, props.view.styled, props.selection)}
        onChange={(e) => props.heading(e.currentTarget.value)}
      >
        <option value="">Text</option>
        <option value="1">Chapter</option>
        <option value="2">Section</option>
      </select>
      <For each={BUTTONS}>
        {(button) => (
          <button
            class={`${button.property}-${button.value}`}
            aria-label={button.name}
            title={button.name}
            aria-pressed={value(button.property) === button.value ? "true" : "false"}
            disabled={props.disabled}
            onPointerDown={stay}
            onMouseDown={stay}
            onClick={() =>
              props.format(
                button.property,
                value(button.property) === button.value ? "" : button.value,
              )
            }
          >
            {button.label}
          </button>
        )}
      </For>
      <select
        aria-label="Font"
        disabled={props.disabled}
        value={value("font")}
        onChange={(e) => props.format("font", e.currentTarget.value)}
      >
        <option value="">Usual font</option>
        <option value="serif">Serif</option>
        <option value="sans">Sans serif</option>
        <option value="mono">Monospace</option>
        <option value="hand">Handwritten</option>
      </select>
      <button
        disabled={props.disabled}
        onPointerDown={stay}
        onMouseDown={stay}
        onClick={() => props.sceneBreak()}
      >
        Scene break
      </button>
    </div>
  );
}
