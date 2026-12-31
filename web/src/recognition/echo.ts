/** How many of the names in a row are the list, and not something said. */
const LIST = 3;

function plain(name: string): string {
  return name.replaceAll(/[.*+?^${}()|[\]\\]/gu, String.raw`\$&`);
}

// spec: DIC#recognition-in-the-browser
/**
 * What was heard without the names to expect where the model only repeats their list: the first few
 * or all of them, in the same order.
 */
export function withoutEcho(heard: string, names: string[]): string {
  // Fewer could well have been said.
  if (names.length < LIST) return heard;
  const some = names
    .slice(0, LIST)
    .map(plain)
    .join(String.raw`[,.\s]+`);
  const rest = names
    .slice(LIST)
    .reduceRight((after, name) => String.raw`(?:[,.\s]+${plain(name)}${after})?`, "");
  const echo = new RegExp(String.raw`(?<![\p{L}\p{N}])${some}${rest}(?![\p{L}\p{N}])[,.]*`, "giu");
  return heard
    .replaceAll(echo, "")
    .replaceAll(/\s{2,}/gu, " ")
    .trim();
}
