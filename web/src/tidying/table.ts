import { fromHalf } from "../recognition/half.js";
import type { Place } from "./weights.js";

/** How many numbers share a scale and a zero. */
const BLOCK = 32;

function nibble(bytes: Uint8Array, i: number): number {
  return (bytes[i >> 1]! >> (4 * (i & 1))) & 15;
}

/**
 * A table with a row of 4-bit numbers for each token, read from its file as it's needed: it's
 * larger than the rest of the model, and only a few rows are ever used.
 */
export class Table {
  private readonly rows = new Map<number, Promise<Float32Array>>();

  constructor(
    private readonly file: Blob,
    private readonly numbers: Place,
    private readonly scales: Place,
    private readonly zeros: Place,
    private readonly width: number,
    /** What the numbers are multiplied by at the end. */
    private readonly by: number,
  ) {}

  private async part({ offset }: Place, row: number, length: number): Promise<ArrayBuffer> {
    const from = offset + row * length;
    return this.file.slice(from, from + length).arrayBuffer();
  }

  private async read(row: number): Promise<Float32Array> {
    const blocks = this.width / BLOCK;
    const [numbers, scales, zeros] = await Promise.all([
      this.part(this.numbers, row, this.width / 2),
      this.part(this.scales, row, blocks * 2),
      this.part(this.zeros, row, blocks / 2),
    ]);
    const [packed, halves, middles] = [
      new Uint8Array(numbers),
      new Uint16Array(scales),
      new Uint8Array(zeros),
    ];
    const read = new Float32Array(this.width);
    for (let block = 0; block < blocks; block += 1) {
      const scale = fromHalf(halves[block]!) * this.by;
      const middle = nibble(middles, block);
      for (let i = block * BLOCK; i < (block + 1) * BLOCK; i += 1) {
        read[i] = (nibble(packed, i) - middle) * scale;
      }
    }
    return read;
  }

  /** The rows of some tokens, one after another. */
  async lookUp(tokens: number[]): Promise<Float32Array> {
    const found = await Promise.all(
      tokens.map((token) => {
        const row = this.rows.get(token) ?? this.read(token);
        this.rows.set(token, row);
        return row;
      }),
    );
    const joined = new Float32Array(tokens.length * this.width);
    for (const [i, row] of found.entries()) joined.set(row, i * this.width);
    return joined;
  }
}
