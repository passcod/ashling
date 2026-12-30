import { For, Show, createMemo, createSignal, onSettled } from "solid-js";
import { standing } from "./account.js";
import { DOCUMENT_EXTENSION, DOCUMENT_TYPE, download, fileName } from "./files.js";
import { type Entry, type Library, type Synced, unsynced } from "./library.js";
import { addEmpty, addFile, fileOf } from "./session.js";
import type { Sync } from "./sync.js";
import { StyleSettings } from "./StyleSettings.js";
import { defaults, setDefault, watchDefaults } from "./style.js";
import { UpdateBanner } from "./UpdateBanner.js";

const when = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

// spec: DOC#documents
export function shownAs({ title, opening }: Pick<Entry, "title" | "opening">): string {
  return title || opening || "Empty document";
}

export function Documents(props: {
  library: Library;
  sync: Sync;
  entries: Entry[];
  note: string | undefined;
  open: (id: string) => void;
}) {
  const [entries, setEntries] = createSignal<Entry[]>(() => props.entries);
  const [message, setMessage] = createSignal<string | undefined>(() => props.note);
  const [synced, setSynced] = createSignal(new Map<string, Synced>());
  const [account, setAccount] = createSignal(() => props.sync.signedIn());
  const [accounts, setAccounts] = createSignal(false);
  let picker: HTMLInputElement | undefined;

  const kept = createMemo(() => entries().filter((e) => e.deletedAt === undefined));
  const deleted = createMemo(() => entries().filter((e) => e.deletedAt !== undefined));

  const refresh = async () => {
    const [list, known] = await Promise.all([props.library.list(), props.library.allSynced()]);
    setEntries(list);
    setSynced(known);
    setAccount(props.sync.signedIn());
  };

  // spec: SYN#uploading
  const state = (entry: Entry): string | undefined => {
    if (!account()) return undefined;
    const known = synced().get(entry.id);
    if (known && known.account !== account()) return "not in this account";
    if (known?.conflict) return "changed in two places";
    return unsynced(entry, known) ? "not uploaded yet" : undefined;
  };

  /** Does something that can fail, says so if it does, and shows what changed. */
  const attempt = async (action: () => Promise<string | void>) => {
    try {
      setMessage((await action()) ?? undefined);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    }
    await refresh();
    props.sync.push();
  };

  const [style, setStyle] = createSignal(defaults());

  onSettled(() => {
    // spec: ACC#identity
    if (account()) setAccounts(true);
    else {
      void standing().then((now) => {
        setAccounts(now !== "no accounts" && now !== "unreachable");
        props.sync.stands(now);
      });
    }
    void refresh();
    const unwatch = props.library.watch(refresh);
    const unwatchDefaults = watchDefaults(() => setStyle(defaults()));
    // Other tabs may have changed documents while this one was out of sight.
    document.addEventListener("visibilitychange", refresh);
    return () => {
      unwatch();
      unwatchDefaults();
      document.removeEventListener("visibilitychange", refresh);
    };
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
        <Show when={props.sync.lapsed() && !account()}>
          <p class="hint">
            You've been signed out, so your documents aren't being uploaded.{" "}
            <a href="#account">Sign in again</a>
          </p>
        </Show>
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
                <Show when={entry().other}>
                  <span class="note">other version</span>
                </Show>
                <Show when={state(entry())}>
                  <span class="note">{state(entry())}</span>
                </Show>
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
        <details>
          <summary>Style</summary>
          <p class="hint">How documents look, unless you choose otherwise in one.</p>
          <StyleSettings
            style={style()}
            set={(setting, value) => {
              if (value) setDefault(setting, value);
            }}
          />
        </details>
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
