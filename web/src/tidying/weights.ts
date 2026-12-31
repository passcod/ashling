/** Where the numbers of a model that are kept in a file beside it are, in bytes. */
export interface Place {
  offset: number;
  length: number;
}

/** The parts of a protobuf message, by number: bytes, or a whole number. */
function* fields(bytes: Uint8Array): Generator<[number, Uint8Array | number]> {
  let at = 0;
  const whole = () => {
    let [value, by] = [0, 1];
    for (;;) {
      const byte = bytes[at]!;
      at += 1;
      value += (byte & 0x7f) * by;
      if (byte < 0x80) return value;
      by *= 0x80;
    }
  };
  while (at < bytes.length) {
    const tag = whole();
    const kind = tag & 7;
    if (kind === 0) {
      yield [tag >>> 3, whole()];
    } else {
      if (kind === 3 || kind === 4) throw new Error("That isn't a model.");
      const fixed = kind === 1 ? 8 : 4;
      const length = kind === 2 ? whole() : fixed;
      yield [tag >>> 3, bytes.subarray(at, at + length)];
      at += length;
    }
  }
}

function all(bytes: Uint8Array, number: number): Uint8Array[] {
  const found: Uint8Array[] = [];
  for (const [n, value] of fields(bytes)) {
    if (n === number && typeof value !== "number") found.push(value);
  }
  return found;
}

// How ONNX numbers its parts.
const GRAPH = 7;
const TENSOR = 5;
const OUTPUT = 12;
const NAME = 8;
const OUTSIDE = 13;

const text = (bytes: Uint8Array | undefined) => new TextDecoder().decode(bytes);

/** What a model calls what it gives. */
export function outputs(model: Uint8Array): string[] {
  const given = all(model, GRAPH).flatMap((graph) => all(graph, OUTPUT));
  return given.map((output) => text(all(output, 1)[0]));
}

/** Where each of a model's tensors is in the file beside it. */
export function places(model: Uint8Array): Map<string, Place> {
  const found = new Map<string, Place>();
  for (const tensor of all(model, GRAPH).flatMap((graph) => all(graph, TENSOR))) {
    const outside = new Map(
      all(tensor, OUTSIDE).map((entry) => [text(all(entry, 1)[0]), text(all(entry, 2)[0])]),
    );
    const length = Number(outside.get("length"));
    if (length) {
      found.set(text(all(tensor, NAME)[0]), { offset: Number(outside.get("offset") ?? 0), length });
    }
  }
  return found;
}
