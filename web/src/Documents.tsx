import { For, Show, createMemo, createSignal, onSettled } from "solid-js";
import { standing } from "./account.js";
import { DOCUMENT_EXTENSION, DOCUMENT_TYPE, download, fileName } from "./files.js";
import type { Entry, Library } from "./library.js";
import { addEmpty, addFile, fileOf } from "./session.js";
import { UpdateBanner } from "./UpdateBanner.js";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

// spec: DOC#documents
export function shownAs({ title, opening }: Pick<Entry, "title" | "opening">): string {
  return title || opening || "Empty document";
}

export function Documents(props: {
  library: Library;
  entries: Entry[];
  note: string | undefined;
  open: (id: string) => void;
}) {
  const [entries, setEntries] = createSignal<Entry[]>(() => props.entries);
  const [message, setMessage] = createSignal<string | undefined>(() => props.note);
  const [accounts, setAccounts] = createSignal(false);
  let picker: HTMLInputElement | undefined;

  const kept = createMemo(() => entries().filter((e) => e.deletedAt === undefined));
  const deleted = createMemo(() => entries().filter((e) => e.deletedAt !== undefined));

  const refresh = async () => setEntries(await props.library.list());

  /** Does something that can fail, says so if it does, and shows what changed. */
  const attempt = async (action: () => Promise<string | void>) => {
    try {
      setMessage((await action()) ?? undefined);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    }
    await refresh();
  };

  onSettled(() => {
    // spec: ACC#identity
    void standing().then((now) => setAccounts(now !== "no accounts" && now !== "unreachable"));
    // Other tabs may have changed documents while this one was out of sight.
    document.addEventListener("visibilitychange", refresh);
    return () => document.removeEventListener("visibilitychange", refresh);
  });

  const start = () => attempt(async () => props.open(await addEmpty(props.library)));

  // spec: DOC#document-files
  const load = async (input: HTMLInputElement) => {
    const file = input.files?.[0];
    if (!file) return;
    await attempt(async () => props.open(await addFile(props.library, await file.text())));
    // So that choosing the same file again counts as a change.
    input.value = "";
  };

  const save = (entry: Entry) =>
    attempt(async () => {
      const name = fileName(shownAs(entry), DOCUMENT_EXTENSION);
      download(name, DOCUMENT_TYPE, await fileOf(props.library, entry.id));
    });

  // spec: DOC#deleting
  const remove = (entry: Entry) =>
    attempt(async () => {
      if (!(await props.library.delete(entry.id))) {
        return "That document is open in another tab. Close it there to delete it.";
      }
    });

  return (
    <div class="app">
      <header class="bar">
        <h1>Ashling</h1>
        <span class="spacer" />
        <Show when={accounts()}>
          <a class="back" href="#account">
            Account
          </a>
        </Show>
        <button onClick={() => picker?.click()}>
          Load<span class="wide"> from file</span>
        </button>
        <button onClick={start}>
          New<span class="wide"> document</span>
        </button>
        <input
          ref={(el) => (picker = el)}
          type="file"
          accept={`.${DOCUMENT_EXTENSION}`}
          hidden
          onChange={(e) => load(e.currentTarget)}
        />
      </header>
      <UpdateBanner />
      <Show when={message()}>
        <div class="message" role="alert">
          {message()}
        </div>
      </Show>
      <main class="documents">
        <Show when={kept().length === 0}>
          <p class="hint">No documents yet.</p>
        </Show>
        <ul>
          <For each={kept()} keyed={(e) => e.id}>
            {(entry) => (
              <li>
                <a class={{ untitled: entry().title === "" }} href={`#${entry().id}`}>
                  {shownAs(entry())}
                </a>
                <span class="edited">{when.format(entry().editedAt)}</span>
                <span class="actions">
                  <button class="quiet" onClick={() => save(entry())}>
                    Save to file
                  </button>
                  <button class="quiet" onClick={() => remove(entry())}>
                    Delete
                  </button>
                </span>
              </li>
            )}
          </For>
        </ul>
        <Show when={deleted().length > 0}>
          <details>
            <summary>Deleted ({deleted().length})</summary>
            <p class="hint">Deleted documents are kept for 30 days.</p>
            <ul>
              <For each={deleted()} keyed={(e) => e.id}>
                {(entry) => (
                  <li>
                    <span class="name">{shownAs(entry())}</span>
                    <span class="edited">deleted {when.format(entry().deletedAt)}</span>
                    <span class="actions">
                      <button
                        class="quiet"
                        onClick={() => attempt(() => props.library.restore(entry().id))}
                      >
                        Restore
                      </button>
                    </span>
                  </li>
                )}
              </For>
            </ul>
          </details>
        </Show>
      </main>
    </div>
  );
}
