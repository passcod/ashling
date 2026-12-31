const bits = new DataView(new ArrayBuffer(4));

/** Numbers as the bits of 16-bit floats, for browsers without arrays of those. */
export function toHalves(from: Float32Array): Uint16Array<ArrayBuffer> {
  const halves = new Uint16Array(from.length);
  for (let i = 0; i < from.length; i += 1) {
    bits.setFloat32(0, from[i]!);
    const whole = bits.getUint32(0);
    const sign = (whole >>> 16) & 0x8000;
    // Rounded first, as that can carry into the exponent.
    const exponent = ((whole >>> 23) & 0xff) - 112;
    const fraction = whole & 0x7fffff;
    if (exponent >= 31) {
      halves[i] = sign | 0x7bff;
    } else if (exponent > 0) {
      const half = (exponent << 10) | (fraction >>> 13);
      const rest = fraction & 0x1fff;
      const up = rest > 0x1000 || (rest === 0x1000 && half % 2 === 1);
      halves[i] = sign | Math.min(0x7bff, half + (up ? 1 : 0));
    } else {
      halves[i] = sign | Math.round(Math.abs(from[i]!) * 2 ** 24);
    }
  }
  return halves;
}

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
