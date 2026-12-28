import { render } from "@solidjs/web";
import { App } from "./App.js";
import { Documents } from "./Documents.js";
import { Library } from "./library.js";
import init from "./pkg/ashling_wasm.js";
import { Session, describeAdopted } from "./session.js";
import { watchForUpdates } from "./UpdateBanner.js";
import "./styles.css";

const root = document.getElementById("root")!;

/** Ends what is on the page now. */
let leave = () => {};

function show(page: () => ReturnType<typeof App>, left: () => void = () => {}): void {
  root.textContent = "";
  const dispose = render(page, root);
  leave = () => {
    dispose();
    left();
  };
}

/** Something to read in place of a page, with a way to the documents. */
function say(text: string): void {
  show(() => (
    <p class="notice">
      {text} <a href="#">All documents</a>
    </p>
  ));
}

function waiting(): void {
  say("This document is open in another tab. Close it there to carry on here.");
}

function open(id: string): void {
  location.hash = id;
}

async function showDocuments(library: Library, signal: AbortSignal, note?: string): Promise<void> {
  const entries = await library.list();
  if (signal.aborted) return;
  show(() => <Documents library={library} entries={entries} note={note} open={open} />);
}

async function showDocument(library: Library, id: string, signal: AbortSignal): Promise<void> {
  const session = await Session.open(library, id, waiting, signal);
  if (signal.aborted) {
    session?.close();
    return;
  }
  leave();
  if (session) {
    show(
      () => <App session={session} />,
      () => session.close(),
    );
    return;
  }
  // Without this, following a link to the same document once it's restored would go nowhere.
  history.replaceState(null, "", location.pathname + location.search);
  await showDocuments(library, signal, "That document isn't here, or was deleted.");
}

async function main(): Promise<void> {
  const [library] = await Promise.all([
    Library.open(() => {
      root.textContent = "Ashling is open in another tab. Close it there to carry on here.";
    }),
    init(),
  ]);
  await describeAdopted(library);
  watchForUpdates();

  let going: AbortController | undefined;
  // spec: DOC#documents
  const go = async () => {
    going?.abort();
    going = new AbortController();
    const { signal } = going;
    leave();
    leave = () => {};
    const id = location.hash.slice(1);
    try {
      await (id ? showDocument(library, id, signal) : showDocuments(library, signal));
    } catch (error) {
      if (!signal.aborted) say(`Ashling couldn't open the document. ${String(error)}`);
    }
  };
  addEventListener("hashchange", go);
  await go();
}

main().catch((error: unknown) => {
  root.textContent = `Ashling couldn't start. ${String(error)}`;
});
