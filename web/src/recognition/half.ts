/** Where the largest of some 16-bit floats is, from their bits. */
export function largest(halves: Uint16Array): number {
  let [at, most] = [0, -Infinity];
  for (let i = 0; i < halves.length; i += 1) {
    const half = halves[i]!;
    // Without the sign, they sort like whole numbers.
    const order = half & 0x8000 ? -(half & 0x7fff) : half;
    if (order > most) [at, most] = [i, order];
  }
  return at;
}

/** A 16-bit float from its bits. */
export function fromHalf(half: number): number {
  const exponent = (half >>> 10) & 0x1f;
  const fraction = half & 0x3ff;
  const size = exponent ? (1 + fraction / 1024) * 2 ** (exponent - 15) : fraction * 2 ** -24;
  return half & 0x8000 ? -size : size;
}
