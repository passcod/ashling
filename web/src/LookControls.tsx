import { For } from "solid-js";

const BUTTONS = [
  { property: "weight", value: "bold", label: "B", name: "Bold" },
  { property: "slant", value: "italic", label: "I", name: "Italic" },
  { property: "underline", value: "single", label: "U", name: "Underline" },
  { property: "strike", value: "single", label: "S", name: "Strikethrough" },
  { property: "caps", value: "small", label: "Aa", name: "Small capitals" },
];

/** Keeps the cursor in the text, and with it the keyboard on a phone. */
export function stay(event: Event): void {
  event.preventDefault();
}

type Set = (property: string, value: string) => void;

// spec: FMT#formatting-of-text
export function LookButtons(props: {
  value: (property: string) => string;
  disabled: boolean;
  set: Set;
}) {
  return (
    <For each={BUTTONS}>
      {({ property, value, label, name }) => (
        <button
          type="button"
          class={`look ${property}-${value}`}
          aria-label={name}
          title={name}
          aria-pressed={props.value(property) === value ? "true" : "false"}
          disabled={props.disabled}
          onPointerDown={stay}
          onMouseDown={stay}
          onClick={() => props.set(property, props.value(property) === value ? "" : value)}
        >
          {label}
        </button>
      )}
    </For>
  );
}

export function FontSelect(props: { value: string; disabled: boolean; set: Set }) {
  return (
    <select
      aria-label="Font"
      disabled={props.disabled}
      value={props.value}
      onChange={(e) => props.set("font", e.currentTarget.value)}
    >
      <option value="">Usual font</option>
      <option value="serif">Serif</option>
      <option value="sans">Sans serif</option>
      <option value="mono">Monospace</option>
      <option value="hand">Handwritten</option>
    </select>
  );
}
