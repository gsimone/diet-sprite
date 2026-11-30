export type Pixels = { data: Uint8ClampedArray; width: number; height: number };

/**
 * A small deterministic random number generator, so that failures can be reproduced.
 */
export function createRandom(seed: number) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * Builds an image from rows of text: `#` is a solid pixel, anything else is transparent.
 */
export function imageFromRows(rows: string[]): Pixels {
  const width = rows[0].length;
  const data = new Uint8ClampedArray(width * rows.length * 4);

  rows.forEach((row, y) => {
    for (let x = 0; x < width; x++) {
      if (row[x] === "#")
        data.fill(255, (y * width + x) * 4, (y * width + x) * 4 + 4);
    }
  });

  return { data, width, height: rows.length };
}

/**
 * An image with a few random blobs of random colors and alpha, and some noise.
 */
export function randomImage(random: () => number, maxSize = 48): Pixels {
  const width = 1 + Math.floor(random() * maxSize);
  const height = 1 + Math.floor(random() * maxSize);
  const data = new Uint8ClampedArray(width * height * 4);

  const blobs = Math.floor(random() * 4);

  for (let b = 0; b < blobs; b++) {
    const cx = random() * width;
    const cy = random() * height;
    const rx = 1 + random() * width * 0.4;
    const ry = 1 + random() * height * 0.4;

    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        if (((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 > 1) continue;

        for (let c = 0; c < 4; c++)
          data[(y * width + x) * 4 + c] = random() * 256;
      }
    }
  }

  const noise = random() < 0.5 ? Math.floor(random() * 6) : 0;

  for (let n = 0; n < noise; n++) {
    const i = Math.floor(random() * width * height) * 4;
    for (let c = 0; c < 4; c++) data[i + c] = random() * 256;
  }

  return { data, width, height };
}
