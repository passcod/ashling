import { render } from "@solidjs/web";
import { AccountPage } from "./AccountPage.js";
import { standing } from "./account.js";
import { App } from "./App.js";
import { Documents } from "./Documents.js";
import { Library } from "./library.js";
import init from "./pkg/ashling_wasm.js";
import { Recordings } from "./recordings.js";
import { RecordingsPage } from "./RecordingsPage.js";
import { Session, describeAdopted } from "./session.js";
import { Sync } from "./sync.js";
import { watchForUpdates } from "./UpdateBanner.js";
import "./styles.css";

const root = document.getElementById("root")!;

/** What comes before the code in the address of an invite. */
const INVITE = "invite/";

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

async function showDocuments(
  library: Library,
  sync: Sync,
  signal: AbortSignal,
  note?: string,
): Promise<void> {
  const entries = await library.list();
  if (signal.aborted) return;
  show(() => <Documents library={library} sync={sync} entries={entries} note={note} open={open} />);
}

async function showAccount(sync: Sync, signal: AbortSignal, invite: string): Promise<void> {
  const now = await standing();
  if (signal.aborted) return;
  sync.stands(now);
  show(() => <AccountPage standing={now} invite={invite} changed={(to) => sync.stands(to)} />);
}

async function showRecordings(library: Library, sync: Sync, signal: AbortSignal): Promise<void> {
  const recordings = await Recordings.open();
  const kept = await recordings.list();
  if (signal.aborted) {
    recordings.close();
    return;
  }
  show(
    () => (
      <RecordingsPage
        recordings={recordings}
        kept={kept}
        library={library}
        sync={sync}
        open={open}
      />
    ),
    () => recordings.close(),
  );
}

async function showDocument(
  library: Library,
  sync: Sync,
  id: string,
  signal: AbortSignal,
): Promise<void> {
  const session = await Session.open(library, id, waiting, signal);
  if (signal.aborted) {
    session?.close();
    return;
  }
  leave();
  if (session) {
    sync.session = session;
    session.onChange = () => {
      sync.soon();
      sync.writing.changed();
    };
    sync.writing.opened();
    // spec: SYN#removal
    sync.onGone = () => {
      leave();
      leave = () => {};
      history.replaceState(null, "", location.pathname + location.search);
      void showDocuments(library, sync, signal, "That document was deleted on another device.");
    };
    show(
      () => <App session={session} library={library} sync={sync} />,
      () => {
        sync.push();
        sync.writing.leave();
        sync.session = undefined;
        session.close();
      },
    );
    return;
  }
  // Without this, following a link to the same document once it's restored would go nowhere.
  history.replaceState(null, "", location.pathname + location.search);
  await showDocuments(library, sync, signal, "That document isn't here, or was deleted.");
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
  const sync = new Sync(library);
  void sync.start();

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
      if (id === "account") await showAccount(sync, signal, "");
      // spec: ACC#invites
      else if (id.startsWith(INVITE)) await showAccount(sync, signal, id.slice(INVITE.length));
      else if (id === "recordings") await showRecordings(library, sync, signal);
      else if (id) await showDocument(library, sync, id, signal);
      else await showDocuments(library, sync, signal);
    } catch (error) {
      if (!signal.aborted) say(`Ashling couldn't open that. ${String(error)}`);
    }
  };
  addEventListener("hashchange", go);
  await go();
}

main().catch((error: unknown) => {
  root.textContent = `Ashling couldn't start. ${String(error)}`;
});
