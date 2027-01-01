import { ALL, LIGHT, SPEECH } from "./choices.js";

/** Where what the device could take is kept in this browser. */
const LEVEL = "ashling-level";
/** What is there for as long as a model is at work, and so after it took the page down with it. */
const BUSY = "ashling-busy";

export interface Level {
  level: number;
  /** Why it isn't what this kind of device starts with. */
  why?: string;
}

// spec: DIC#what-is-used-by-default
/** What to start with, going by what little a browser tells of its device. */
function usual(): Level {
  const { userAgentData, deviceMemory = 8 } = navigator as {
    userAgentData?: { mobile: boolean };
    deviceMemory?: number;
  };
  if (deviceMemory <= 4) return { level: LIGHT };
  // An iPad says it's a Mac, but no Mac has a touch screen.
  const tablet = navigator.userAgent.includes("Macintosh") && navigator.maxTouchPoints > 1;
  const mobile =
    userAgentData?.mobile || tablet || /Android|iPhone|iPad|Mobi/u.test(navigator.userAgent);
  return { level: mobile ? SPEECH : ALL };
}

export function recallLevel(): Level {
  try {
    const kept = localStorage.getItem(LEVEL);
    return kept ? (JSON.parse(kept) as Level) : usual();
  } catch {
    return usual();
  }
}

export function rememberLevel(level: Level): void {
  localStorage.setItem(LEVEL, JSON.stringify(level));
}

export function forgetLevel(): Level {
  localStorage.removeItem(LEVEL);
  return usual();
}

let working = 0;
let letGo: (() => void) | undefined;

function raise(): void {
  if (letGo) return;
  localStorage.setItem(BUSY, "yes");
  // Other tabs can tell by this that the page is still there.
  const until = new Promise<void>((done) => (letGo = done));
  void navigator.locks.request(BUSY, { mode: "shared" }, () => until);
}

function lower(): void {
  if (!letGo) return;
  localStorage.removeItem(BUSY);
  letGo();
  letGo = undefined;
}

/** Notes that a model is at work, until what this returns is called. */
export function atWork(): () => void {
  working += 1;
  raise();
  let over = false;
  return () => {
    if (over) return;
    over = true;
    working -= 1;
    if (working === 0) lower();
  };
}

addEventListener("pagehide", lower);
document.addEventListener("visibilitychange", () => {
  // A phone closes pages that aren't looked at whenever it needs the room.
  if (document.visibilityState === "hidden") lower();
  else if (working > 0) raise();
});

/** Whether the page went away the last time while a model was at work. */
export async function crashed(): Promise<boolean> {
  if (letGo || !localStorage.getItem(BUSY)) return false;
  return navigator.locks.request(BUSY, { ifAvailable: true }, (lock) => {
    if (lock) localStorage.removeItem(BUSY);
    return lock !== null;
  });
}
