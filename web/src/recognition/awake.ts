/** How long to wait before looking again whether something is done, in milliseconds. */
const AGAIN = 1;

interface Device {
  queue: { submit(work: []): void };
}

interface Buffers {
  prototype: { mapAsync(...how: unknown[]): Promise<void> };
}

let current: Device | undefined;

/**
 * Has the browser notice at once when what is read from the graphics processor is ready.
 * Firefox otherwise only looks ten times a second, or when it's given more to do, so it's given
 * nothing to do: https://bugzilla.mozilla.org/show_bug.cgi?id=1870699
 */
export function keepAwake(device: Device): void {
  const patched = current !== undefined;
  current = device;
  if (patched) return;
  const { GPUBuffer } = globalThis as unknown as { GPUBuffer: Buffers };
  const { mapAsync } = GPUBuffer.prototype;
  let waiting = 0;
  let nudging: ReturnType<typeof setInterval> | undefined;
  GPUBuffer.prototype.mapAsync = async function map(...how) {
    waiting += 1;
    nudging ??= setInterval(() => current?.queue.submit([]), AGAIN);
    try {
      await mapAsync.apply(this, how);
    } finally {
      waiting -= 1;
      if (waiting === 0) {
        clearInterval(nudging);
        nudging = undefined;
      }
    }
  };
}
