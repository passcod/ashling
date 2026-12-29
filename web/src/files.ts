export function download(name: string, type: string, contents: string | Blob): void {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([contents], { type }));
  link.download = name;
  link.click();
  URL.revokeObjectURL(link.href);
}

/** A file name from what a document is shown as, without what file systems object to. */
export function fileName(shownAs: string, extension: string): string {
  const name = shownAs
    .replaceAll(/[\p{Cc}\s\\/:*?"<>|]+/gu, " ")
    .trim()
    .slice(0, 80);
  return `${name || "Untitled"}.${extension}`;
}

export const DOCUMENT_TYPE = "application/json";
export const DOCUMENT_EXTENSION = "ashling";
