import type { Aside } from "./pkg/ashling_wasm.js";
import type { Model } from "./recognition/models.js";
import type { Style } from "./style.js";

export interface Passkey {
  id: string;
  /** Empty when the author hasn't given it one. */
  name: string;
  added: number;
  used: number;
  /** Whether this browser signed in with it. */
  here: boolean;
}

export interface Account {
  id: string;
  passkeys: Passkey[];
  /** The author's defaults for the style of documents. */
  style: Style;
}

/** What the server says about this browser, or that it can't be reached or has no accounts. */
export type Standing = Account | "signed out" | "no accounts" | "unreachable";

interface Started<T> {
  ceremony: string;
  options: { publicKey: T };
}

// So that these are found from wherever the editor is served.
const API = "../api/";

async function reach(path: string, request: RequestInit): Promise<Response> {
  return fetch(API + path, request).catch(() => {
    throw new Error("The server can't be reached. Check the connection and try again.");
  });
}

function send(method: string, path: string, body?: unknown): Promise<Response> {
  return reach(path, {
    method,
    headers: body === undefined ? {} : { "content-type": "application/json" },
    body: body === undefined ? null : JSON.stringify(body),
  });
}

/** Asks for something, and throws the server's reason if it refuses. */
async function ask(method: string, path: string, body?: unknown): Promise<Response> {
  const response = await send(method, path, body);
  if (!response.ok) throw new Error((await response.text()) || "The server couldn't do that.");
  return response;
}

// spec: ACC#identity
export async function standing(): Promise<Standing> {
  let response: Response;
  try {
    response = await send("GET", "account");
  } catch {
    return "unreachable";
  }
  if (response.status === 401) return "signed out";
  if (response.status === 404) return "no accounts";
  return response.ok ? ((await response.json()) as Account) : "unreachable";
}

/** Has the browser make or use a passkey, and gives the server its answer. */
async function answer<T>(
  path: string,
  { ceremony }: Started<T>,
  passkey: () => Promise<Credential | null>,
): Promise<Account> {
  const credential = await passkey().catch((error: unknown) => {
    const name = error instanceof DOMException ? error.name : "";
    if (name === "InvalidStateError") {
      throw new Error("This device already has a passkey for the account.");
    }
    if (name === "NotAllowedError") throw new Error("No passkey was given.");
    throw error;
  });
  const response = await ask("POST", `${path}/finish`, { ceremony, credential });
  return (await response.json()) as Account;
}

async function makePasskey(path: string, body?: unknown): Promise<Account> {
  const response = await ask("POST", path, body);
  const started = (await response.json()) as Started<PublicKeyCredentialCreationOptionsJSON>;
  const publicKey = PublicKeyCredential.parseCreationOptionsFromJSON(started.options.publicKey);
  return answer(path, started, () => navigator.credentials.create({ publicKey }));
}

// spec: ACC#invites
export function createAccount(invite: string): Promise<Account> {
  return makePasskey("accounts", { invite });
}

// spec: ACC#passkeys
export function addPasskey(): Promise<Account> {
  return makePasskey("passkeys");
}

// spec: ACC#passkeys
export async function renamePasskey(id: string, name: string): Promise<Account> {
  return (await (await ask("PATCH", `passkeys/${id}`, { name })).json()) as Account;
}

export async function removePasskey(id: string): Promise<void> {
  await ask("DELETE", `passkeys/${id}`);
}

// spec: ACC#passkeys
export async function signIn(): Promise<Account> {
  const response = await ask("POST", "session");
  const started = (await response.json()) as Started<PublicKeyCredentialRequestOptionsJSON>;
  const publicKey = PublicKeyCredential.parseRequestOptionsFromJSON(started.options.publicKey);
  return answer("session", started, () => navigator.credentials.get({ publicKey }));
}

// spec: ACC#defaults
export async function keepDefaults(style: Record<string, string | null>): Promise<Account> {
  return (await (await ask("PATCH", "account", { style })).json()) as Account;
}

// spec: ACC#sessions
export async function signOut(): Promise<void> {
  await ask("DELETE", "session");
}

// spec: DIC#transcription
/** What is said in a recording, if anything, expecting the names given one to a line. */
export async function transcribe(recording: Blob, names: string): Promise<string> {
  const path = `transcripts?${new URLSearchParams({ names })}`;
  const response = await reach(path, { method: "POST", body: recording });
  if (response.status === 401) throw new Error("Sign in to your account to transcribe recordings.");
  if (response.status === 404) throw new Error("This server can't transcribe recordings.");
  if (!response.ok) {
    throw new Error((await response.text()) || "The recording couldn't be transcribed.");
  }
  const { text } = (await response.json()) as { text: string };
  return text.trim();
}

// spec: DIC#what-isnt-the-text
/** Finds what in a transcript isn't meant for the text, or returns nothing if that isn't offered.
 * `before` is what was said just before it. */
export async function findAsides(transcript: string, before: string): Promise<Aside[] | undefined> {
  const response = await send("POST", "asides", { before, transcript });
  if (response.status === 404) return undefined;
  if (!response.ok) throw new Error((await response.text()) || "Try again later.");
  return ((await response.json()) as { marks: Aside[] }).marks;
}

// spec: DIC#recognition-in-the-browser
/** The models the server has for recognising speech in the browser. */
export async function models(): Promise<Model[]> {
  const response = await send("GET", "models");
  // Nobody is signed in, or the server doesn't have any.
  if (response.status === 401 || response.status === 404) return [];
  if (!response.ok) throw new Error(await response.text());
  return (await response.json()) as Model[];
}
