import { For, Show } from "solid-js";
import { SETTINGS, chosen, type Style } from "./style.js";

// spec: FMT#document-style
/** Chooses how documents look: one, if there are `defaults` to leave settings to, or all. */
export function StyleSettings(props: {
  style: Style;
  defaults?: Style | undefined;
  disabled?: boolean;
  /** Called with nothing for a setting left to the default. */
  set: (setting: string, value: string | undefined) => void;
}) {
  return (
    <div class="style-settings">
      <For each={SETTINGS}>
        {(setting) => {
          const nameOf = (value: string) => setting.values.find(([v]) => v === value)![1];
          return (
            <label>
              <span>{setting.name}</span>
              <select
                disabled={props.disabled ?? false}
                value={
                  props.defaults && !(setting.setting in props.style)
                    ? ""
                    : chosen(setting, props.style)
                }
                onChange={(e) => props.set(setting.setting, e.currentTarget.value || undefined)}
              >
                <Show when={props.defaults}>
                  {(defaults) => (
                    <option value="">
                      My default ({nameOf(chosen(setting, defaults())).toLowerCase()})
                    </option>
                  )}
                </Show>
                <For each={setting.values}>
                  {([value, name]) => <option value={value}>{name}</option>}
                </For>
              </select>
            </label>
          );
        }}
      </For>
    </div>
  );
}
