import type { LayerId } from "./pkg/ashling_wasm.js";
import type { Library } from "./library.js";

/** Where the layers whose text is hidden are kept in this browser, by document. */
const HIDING = "ashling-hiding";

function all(): Record<string, LayerId[]> {
  try {
    return JSON.parse(localStorage.getItem(HIDING) ?? "{}") as Record<string, LayerId[]>;
  } catch {
    return {};
  }
}

// spec: LST#hiding-classified-text
/** The layers whose text is hidden in a document. */
export function hidingIn(document: string): LayerId[] {
  return all()[document] ?? [];
}

/** Keeps which layers have their text hidden in a document. */
export async function keepHiding(
  library: Library,
  document: string,
  layers: LayerId[],
): Promise<void> {
  const known = new Set((await library.list()).map((d) => d.id));
  const kept = Object.entries(all()).filter(([id]) => known.has(id) && id !== document);
  if (layers.length > 0) kept.push([document, layers]);
  if (kept.length === 0) localStorage.removeItem(HIDING);
  else localStorage.setItem(HIDING, JSON.stringify(Object.fromEntries(kept)));
}
