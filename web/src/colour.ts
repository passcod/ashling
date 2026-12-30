import type { LayerId } from "./pkg/ashling_wasm.js";

// spec: LST#markings
/** A distinct colour per layer: hues spread by the golden angle. */
export function colour(layer: LayerId): string {
  return `oklch(0.62 0.17 ${(layer * 137.508) % 360})`;
}
