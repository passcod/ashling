import { For, Match, Show, Switch, createSignal } from "solid-js";
import {
  type Account,
  type Passkey,
  type Standing,
  addPasskey,
  createAccount,
  removePasskey,
  renamePasskey,
  signIn,
  signOut,
  standing,
} from "./account.js";
import { DictationSettings } from "./recognition/DictationSettings.js";
import type { Recording } from "./recordings.js";
import { UpdateBanner } from "./UpdateBanner.js";

const day = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });

export function AccountPage(props: {
  standing: Standing;
  invite: string;
  /** Called when the author signs in or out here. */
  changed: (now: Standing) => void;
  sound: (recording: Recording) => Promise<Blob>;
}) {
  const [now, setNow] = createSignal<Standing>(() => props.standing);
  const [message, setMessage] = createSignal<string>();
  const [busy, setBusy] = createSignal(false);
  const [invite, setInvite] = createSignal(() => props.invite);
  const [invited, setInvited] = createSignal(() => props.invite !== "");

  const account = () => {
    const current = now();
    return typeof current === "string" ? undefined : current;
  };

  /** Does something that leaves the browser signed in or out, and says so if it fails. */
  const attempt = async (action: () => Promise<Standing>) => {
    setBusy(true);
    setMessage(undefined);
    try {
      const next = await action();
      setNow(next);
      props.changed(next);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    }
    setBusy(false);
  };

  const create = () =>
    attempt(async () => {
      const created = await createAccount(invite());
      // The code is used up, so there's no use in coming back to it.
      history.replaceState(null, "", "#account");
      setInvite("");
      setInvited(false);
      return created;
    });

  const remove = (passkey: Passkey) => {
    const question = passkey.here
      ? "Remove the passkey this browser signed in with? You'll be signed out here."
      : "Remove this passkey? It signs out everywhere it was used.";
    if (!confirm(question)) return;
    void attempt(async () => {
      await removePasskey(passkey.id);
      return standing();
    });
  };

  return (
    <div class="app">
      <header class="bar">
        <a class="back" href="#" title="All documents">
          ‹ Documents
        </a>
        <h1>Account</h1>
      </header>
      <UpdateBanner />
      <Show when={message()}>
        <div class="message" role="alert">
          {message()}
        </div>
      </Show>
      <main class="account">
        <Switch>
          <Match when={account()}>
            {(signedIn: () => Account) => (
              <>
                <p>
                  You're signed in, and your documents are the same on every device that is. They
                  stay in this browser when you sign out.
                </p>
                <h2>Passkeys</h2>
                <ul>
                  <For each={signedIn().passkeys} keyed={(p) => p.id}>
                    {(passkey) => (
                      <li>
                        <input
                          class="title"
                          aria-label="Passkey name"
                          placeholder="Name this passkey"
                          maxlength={100}
                          value={passkey().name}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") e.currentTarget.blur();
                          }}
                          onChange={(e) => {
                            const { value } = e.currentTarget;
                            void attempt(() => renamePasskey(passkey().id, value));
                          }}
                        />
                        <span class="hint">
                          Added {day.format(passkey().added)}, last used{" "}
                          {day.format(passkey().used)}
                          <Show when={passkey().here}> (used here)</Show>
                        </span>
                        <Show when={signedIn().passkeys.length > 1}>
                          <button class="quiet" disabled={busy()} onClick={() => remove(passkey())}>
                            Remove
                          </button>
                        </Show>
                      </li>
                    )}
                  </For>
                </ul>
                <Show when={signedIn().passkeys.length === 1}>
                  <p class="hint">
                    If you lose your only passkey, you can't sign in. Add another, on your phone or
                    a security key for example.
                  </p>
                </Show>
                <div class="account-actions">
                  <button disabled={busy()} onClick={() => attempt(addPasskey)}>
                    Add a passkey
                  </button>
                  <button
                    disabled={busy()}
                    onClick={() =>
                      attempt(async () => {
                        await signOut();
                        return "signed out";
                      })
                    }
                  >
                    Sign out
                  </button>
                </div>
                <DictationSettings sound={props.sound} />
              </>
            )}
          </Match>
          <Match when={now() === "signed out"}>
            <Show when={!invited()}>
              <h2>Sign in</h2>
              <button disabled={busy()} onClick={() => attempt(signIn)}>
                Sign in with a passkey
              </button>
            </Show>
            <h2>Create an account</h2>
            <p>
              An account is only a passkey, which this device keeps and unlocks with your
              fingerprint, face or PIN. <a href="/privacy">What Ashling keeps about you</a>
            </p>
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void create();
              }}
            >
              <label>
                Invite code
                <input
                  value={invite()}
                  autocomplete="off"
                  autocapitalize="none"
                  spellcheck={false}
                  required
                  onInput={(e) => setInvite(e.currentTarget.value)}
                />
              </label>
              <button disabled={busy()}>Create account</button>
            </form>
          </Match>
          <Match when={now() === "no accounts"}>
            <p>There are no accounts here. Documents are kept in this browser.</p>
          </Match>
          <Match when={now() === "unreachable"}>
            <p>The server can't be reached, so your account can't be shown.</p>
            <button disabled={busy()} onClick={() => attempt(standing)}>
              Try again
            </button>
          </Match>
        </Switch>
      </main>
    </div>
  );
}
