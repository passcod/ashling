export function download(name: string, type: string, contents: BlobPart): void {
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

// spec: DOC#formatted-forms
/** What a document can be exported as. */
export const FORMS = [
  { extension: "txt", name: "Plain text", type: "text/plain" },
  { extension: "md", name: "Markdown", type: "text/markdown" },
  { extension: "tex", name: "LaTeX", type: "application/x-tex" },
  { extension: "typ", name: "Typst", type: "text/vnd.typst" },
  {
    extension: "docx",
    name: "Word",
    type: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  },
  { extension: "odt", name: "OpenDocument", type: "application/vnd.oasis.opendocument.text" },
];

export const DOCUMENT_TYPE = "application/json";
export const DOCUMENT_EXTENSION = "ashling";
