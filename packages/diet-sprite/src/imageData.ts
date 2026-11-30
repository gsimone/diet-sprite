import type { Texture } from "three";

const CANVAS_ID = "bvc-image";

/**
 * What the pixels of a sprite can be read from: anything that has a size and that a canvas can
 * draw. A `<video>` is not one, its frame has to be drawn on a canvas first.
 */
export type SpriteImage =
  | HTMLImageElement
  | HTMLCanvasElement
  | ImageBitmap
  | OffscreenCanvas;

/**
 * The image of what was given: itself, or the `image` of a texture. Throws when it has no pixels
 * to read yet, which is what an image or a texture that is still loading looks like.
 */
export function toImage(imageOrTexture: SpriteImage | Texture): SpriteImage {
  const image: SpriteImage | undefined | null =
    imageOrTexture && "image" in imageOrTexture
      ? imageOrTexture.image
      : (imageOrTexture as SpriteImage);

  if (!image || !(image.width > 0) || !(image.height > 0)) {
    throw new Error(
      "diet-sprite: the image has no pixels to read. An image or a texture that is still loading " +
        "is empty: make the geometry once it has loaded, in the callback of the loader or after " +
        "`await image.decode()`."
    );
  }

  return image;
}

let readbackContext: CanvasRenderingContext2D | undefined;

/**
 * The largest slice that is read through the readback canvas.
 * Measured in Chrome: reading 128x128 pixels takes 0.03ms on the readback canvas and 0.4ms on a
 * default one, both take 0.5ms at 512x512, and the default canvas is ~25% faster at 2048x2048.
 */
const MAX_READBACK_PIXELS = 512 * 512;

/**
 * Returns a 2d context with a cleared canvas of the given size.
 * A canvas with the id `bvc-image` attached to the document is used when there is one.
 *
 * `readback` picks the canvas that is kept on the CPU (`willReadFrequently`) and reused between
 * calls. Reading it back is a plain copy, where a default canvas has to be downloaded from the GPU:
 * a fixed cost that dwarfs everything else for small slices.
 */
const getContext = (width: number, height: number, readback: boolean) => {
  const attached = document.getElementById(CANVAS_ID);

  let ctx: CanvasRenderingContext2D;

  if (attached instanceof HTMLCanvasElement) {
    ctx = attached.getContext("2d")!;
  } else if (!readback) {
    const canvas = document.createElement("canvas");
    canvas.id = CANVAS_ID;
    ctx = canvas.getContext("2d")!;
  } else {
    if (!readbackContext) {
      const canvas = document.createElement("canvas");
      canvas.id = CANVAS_ID;
      readbackContext = canvas.getContext("2d", { willReadFrequently: true })!;
    }

    ctx = readbackContext;
  }

  // setting the size of a canvas clears it and resets the context
  ctx.canvas.width = width;
  ctx.canvas.height = height;

  return ctx;
};

/**
 * Extracts the ImageData of a single slice of an image.
 *
 * @param img The image element to extract data from
 * @param slices The number of horizontal and vertical slices [horizontal, vertical]
 * @param indices The indices of the slice to extract [horizontal, vertical]
 * @returns ImageData for the specified slice
 */
const getSliceImageData = (
  img: SpriteImage,
  slices: [number, number],
  indices: [number, number]
): ImageData => {
  /**
   * Size of a single slice in the source image
   */
  const sliceWidth = img.width / slices[0];
  const sliceHeight = img.height / slices[1];

  /**
   * The readback canvas is only used for 1:1 copies: a slice with a fractional size has to be
   * resampled to fit the canvas, which the CPU and the GPU don't round the same way.
   */
  const readback =
    Number.isInteger(sliceWidth) &&
    Number.isInteger(sliceHeight) &&
    sliceWidth * sliceHeight <= MAX_READBACK_PIXELS;

  const ctx = getContext(sliceWidth, sliceHeight, readback);
  const { width, height } = ctx.canvas;

  ctx.drawImage(
    img,
    sliceWidth * indices[0],
    sliceHeight * indices[1],
    sliceWidth,
    sliceHeight, // source rect
    0,
    0,
    width,
    height // destination rect (full canvas)
  );

  return ctx.getImageData(0, 0, width, height);
};

/**
 * Extracts ImageData by drawing all sprite slices on top of each other.
 * This creates an accumulated view of all sprites in the sprite sheet, the size of a single slice.
 *
 * @param img The image element to extract data from
 * @param slices The number of horizontal and vertical slices [horizontal, vertical]
 * @returns ImageData containing all sprites drawn together
 */
const getAccumulatedImageData = (
  img: SpriteImage,
  slices: [number, number]
): ImageData => {
  /**
   * Number of slices
   */
  const [hs, vs] = slices;

  /**
   * Size of a single slice in the source image
   */
  const sliceWidth = img.width / hs;
  const sliceHeight = img.height / vs;

  // the GPU is faster at blending many slices than the CPU
  const ctx = getContext(sliceWidth, sliceHeight, false);
  const { width, height } = ctx.canvas;

  for (let vi = 0; vi < vs; vi++) {
    for (let hi = 0; hi < hs; hi++) {
      ctx.drawImage(
        img,
        hi * sliceWidth,
        vi * sliceHeight,
        sliceWidth,
        sliceHeight, // source rect
        0,
        0,
        width,
        height // destination rect (full canvas = one slice)
      );
    }
  }

  return ctx.getImageData(0, 0, width, height);
};

/**
 * The last pixels read from each image, so that generating again from the same image with a
 * different threshold, vertex count or algorithm doesn't have to go through the canvas.
 *
 * Nothing is kept alive by it: entries go away with their image and the pixels are only weakly held.
 */
const lastRead = new WeakMap<
  SpriteImage,
  { key: string; src: string; imageData: WeakRef<ImageData> }
>();

/**
 * Tells if an image always gives the same pixels for the same `sourceOf`: a loaded `<img>` does,
 * and so does an `ImageBitmap`, which can't change. A canvas can be drawn on at any time.
 */
export const isStable = (img: SpriteImage) =>
  (typeof HTMLImageElement !== "undefined" &&
    img instanceof HTMLImageElement &&
    img.complete) ||
  (typeof ImageBitmap !== "undefined" && img instanceof ImageBitmap);

/** What an image shows, for the ones that can be pointed somewhere else. */
export const sourceOf = (img: SpriteImage) =>
  "src" in img ? (img as HTMLImageElement).src : "";

/**
 * Reads the pixels of a slice of an image, or of all its slices drawn on top of each other.
 *
 * @param img The image element to extract data from
 * @param slices The number of horizontal and vertical slices [horizontal, vertical]
 * @param indices The indices of the slice to extract [horizontal, vertical]
 * @param accumulate Draw every slice on top of each other instead of extracting a single one
 */
export const readImageData = (
  img: SpriteImage,
  slices: [number, number],
  indices: [number, number],
  accumulate = false
): ImageData => {
  // drawing a single slice on top of nothing is just extracting it
  accumulate = accumulate && slices[0] * slices[1] > 1;

  const isCacheable = typeof WeakRef !== "undefined" && isStable(img);
  const src = sourceOf(img);

  const key = `${img.width}x${img.height}/${slices}/${accumulate || indices}`;

  if (isCacheable) {
    const cached = lastRead.get(img);

    if (cached && cached.key === key && cached.src === src) {
      const imageData = cached.imageData.deref();

      if (imageData) return imageData;
    }
  }

  const imageData = accumulate
    ? getAccumulatedImageData(img, slices)
    : getSliceImageData(img, slices, indices);

  if (isCacheable) {
    lastRead.set(img, { key, src, imageData: new WeakRef(imageData) });
  }

  return imageData;
};
