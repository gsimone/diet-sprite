import type { Texture } from "three";
import { Filter } from "./filters";
import {
  SpriteImage,
  isStable,
  readImageData,
  sourceOf,
  toImage,
} from "./imageData";
import {
  addPixels,
  bakeSprite,
  beginSprite,
  getSharedSpriteCuts,
  getSpriteRows,
  keepSprite,
} from "./wasm";

/**
 * How the height is divided between the stacked quads:
 * - `optimal` places the cuts where they give the smallest total area
 * - `uniform` gives every quad the same height, over the height of the sprite
 * - `grid` gives every frame of a flipbook quads on the same rows, of the same height: only
 *   their width changes from a frame to the next. The rows are the ones of `gridRows`
 * - `shared` gives every frame quads on the same rows as well, but cut where it makes the quads
 *   of all the frames the smallest instead of at the same height
 *
 * On a single sprite, or with `accumulateSprites`, there is one geometry and nothing to share:
 * `shared` is then `optimal`.
 */
export type QuadSplit = "optimal" | "uniform" | "grid" | "shared";

/**
 * The shape of each of the stacked quads:
 * - `rectangle` its left and right sides are vertical, it is as wide as the sprite is at its
 *   widest between its top and its bottom
 * - `trapezoid` its left and right sides lean to follow the sprite. It has the same four
 *   vertices and never leaves the image, and covers less of what is around the sprite
 */
export type QuadShape = "rectangle" | "trapezoid";

/**
 * The settings of a geometry. Every one of them has a default, so they are given as `Options`.
 */
export type Settings = {
  /**
   * The vertices of the polygon of the `convex-hull` algorithm, which doesn't have more than
   * that. 8 by default. A polygon has at least 3: fewer are taken as 3, the triangle. The
   * `stacked-quads` algorithm doesn't use it.
   */
  vertices: number;
  /**
   * Multiplies the area of the geometry in `data.areaReduction`, which becomes
   * `1 - (1 - areaReduction) * scale`. The geometry itself is the same. 1 by default.
   */
  scale: number;
  /**
   * A pixel is solid when what the filter measures in it, from 0 to 1, is over this.
   * 0.01 by default: with the `alpha` filter, the pixels with an alpha of 1 or 2 out of 255
   * are not solid, and the geometry can leave them out. With 0, every pixel that is not fully
   * transparent is solid.
   */
  threshold: number;
  /**
   * The cells of a flipbook, as `[columns, rows]`. `[1, 1]`, the default, is a single sprite.
   */
  slices: [number, number];
  /**
   * The cell of the flipbook to make the geometry for, as `[column, row]` from the top left.
   * With `accumulateSprites`, the cell that the uvs point to.
   */
  indices: [number, number];
  /**
   * What is measured in a pixel to tell if it is solid: its `alpha`, its `luminance` or its `value`.
   */
  filter: Filter;
  /**
   * Makes one geometry that covers every frame of the flipbook, instead of the one of the cell
   * in `indices`. Off by default.
   */
  accumulateSprites?: boolean;
  /**
   * A color that is never solid, for images that use one instead of transparency. How close to
   * it a pixel has to be is the threshold as well.
   */
  alphaColor?: [number, number, number];
  /**
   * The number of pixels left around the solid pixels of the sprite, in every direction but never
   * out of the image. A geometry that fits the solid pixels exactly cuts the soft edge that
   * texture filtering and smaller mipmaps add around them once the sprite is drawn. 1 is enough
   * for a sprite drawn at its own size. A sprite drawn much smaller needs at most about as many
   * pixels as it is times smaller, and often fewer.
   *
   * It doesn't bring back the pixels that are under the `threshold`, which can be further from
   * the solid pixels than the padding: to keep those, lower the `threshold`.
   */
  padding: number;
  /**
   * The shape of the generated geometry:
   * - `convex-hull` a single convex polygon with the requested number of vertices
   * - `stacked-quads` quads stacked on top of each other, each as wide as the sprite is there:
   *   `quads` of them at most, cut as `quadSplit` says, with the shape of `quadShape`
   */
  algorithm: "convex-hull" | "stacked-quads";
  /**
   * Keeps the polygon of the `convex-hull` algorithm inside the image, or inside its slice of a
   * flipbook, so that it can't show what is next to it. The polygon can be smaller without it when
   * it has few vertices, which is only safe when there is nothing but transparency around the sprite.
   * Triangles always go outside: with 3 vertices, the geometry is the smallest triangle that is
   * found around the sprite.
   */
  stayInside: boolean;
  /**
   * The number of quads of the `stacked-quads` algorithm, which doesn't use the number of vertices.
   * 8 by default. Not used when `gridRows` gives the rows of the cuts.
   */
  quads: number;
  /**
   * How the height of the sprite is divided between the quads of the `stacked-quads` algorithm.
   */
  quadSplit: QuadSplit;
  /**
   * The shape of the quads of the `stacked-quads` algorithm, rectangles unless asked otherwise.
   */
  quadShape: QuadShape;
  /**
   * The rows of the image, or of a slice of a flipbook, that the quads of the `grid` split are
   * on:
   *
   * - `content`, the default: the rows that have solid pixels in at least one frame, shared
   *   equally between the quads, so that no quad is spent on rows that are always empty. They
   *   are the rows that `getSolidRows` gives.
   * - `frame`: the whole height of the frame, whatever is in it.
   * - Two rows `[top, bottom)`, shared equally between the quads.
   * - More rows are the cuts themselves: the row where each quad starts, then the one where the
   *   last ends. There is a quad between each row and the next whatever `quads` is, and they
   *   don't have to be as tall as each other. The `shared` split does this with the rows that
   *   `getSharedCuts` gives.
   */
  gridRows?: number[] | "content" | "frame";
  /**
   * Makes the geometry of a frame of a flipbook cover the frame that follows it as well, the
   * first one following the last. A geometry that only fits its own frame cuts into the next one
   * while the two are blended.
   */
  coverNextFrame: boolean;
};

/**
 * The settings that are given: any of them, the others keep their default.
 */
export type Options = Partial<Settings>;

const DEFAULT_SETTINGS: Settings = {
  vertices: 8,
  threshold: 0.01,
  slices: [1, 1],
  indices: [0, 0],
  scale: 1,
  filter: "alpha",
  accumulateSprites: false,
  algorithm: "convex-hull",
  stayInside: true,
  quads: 8,
  quadSplit: "optimal",
  quadShape: "rectangle",
  coverNextFrame: false,
  padding: 0,
};

/**
 * Generates the buffers of a geometry around the solid pixels of an image.
 *
 * The pixels are read here, with a canvas. What is made of them is not: the geometry comes from
 * the same Rust code as the command line tool, compiled to WebAssembly.
 */
export class PolygonGenerator {
  /**
   * `areaReduction` is the share of the image, or of the cell of a flipbook, that the geometry
   * doesn't cover: 1 without solid pixels, under 0 for a geometry that is larger than the image.
   */
  data: {
    areaReduction: number;
  } = {
    areaReduction: 0,
  };

  /** Three vertices for every triangle, counter clockwise. */
  index: Uint32Array;
  /** `x, y, z` for every vertex: `x` and `y` from -0.5 to 0.5 with `y` pointing up, `z` at 0. */
  positions: Float32Array;
  /** `u, v` for every vertex, in the whole image, `v` pointing up. */
  uv: Float32Array;

  defaultSettings = DEFAULT_SETTINGS;

  /** The settings that were used: the ones that were given, over the defaults. */
  settings: Settings;

  /** The pixels that were read: the cell in `indices`, or every cell drawn on top of the others. */
  imageData: ImageData;

  /** The vertices that were asked for: `settings.vertices`. */
  vertices: number;

  /**
   * @param imageOrTexture A loaded image, a canvas, an `ImageBitmap`, or a texture that has
   * one. Its pixels are read with a canvas. It throws when there are no pixels to read yet
   * @param options What to make, see `Settings`. The defaults when left out
   * @param vertices The former place of `options.vertices`, which it overrides when given
   */
  constructor(
    imageOrTexture: SpriteImage | Texture,
    options: Options = {},
    vertices?: number
  ) {
    const img = toImage(imageOrTexture);

    this.settings = { ...this.defaultSettings, ...options };
    if (vertices !== undefined) this.settings.vertices = vertices;
    this.vertices = this.settings.vertices;

    const {
      slices,
      indices,
      accumulateSprites,
      filter,
      threshold,
      alphaColor,
    } = this.settings;

    const frames = slices[0] * slices[1];
    const isQuads = this.settings.algorithm === "stacked-quads";

    // The rows that the frames share are worked out first: it reads every frame, and makes
    // sprites of its own on the way.
    const [quadSplit, gridRows] = isQuads
      ? getSplit(img, this.settings)
      : [this.settings.quadSplit as BakeSplit, undefined];

    let nextFrame: ImageData | undefined;

    if (this.settings.coverNextFrame && !accumulateSprites && frames > 1) {
      const next = (indices[1] * slices[0] + indices[0] + 1) % frames;

      // read before the frame itself, which is then the one that stays cached
      nextFrame = readImageData(img, slices, [
        next % slices[0],
        Math.floor(next / slices[0]),
      ]);
    }

    this.imageData = readImageData(img, slices, indices, accumulateSprites);

    beginSprite(this.imageData.width, this.imageData.height);
    addPixels(this.imageData, filter, threshold, alphaColor);

    if (nextFrame) addPixels(nextFrame, filter, threshold, alphaColor);

    const geometry = bakeSprite({
      algorithm: this.settings.algorithm,
      count: isQuads ? this.settings.quads : this.vertices,
      quadSplit,
      quadShape: this.settings.quadShape,
      gridRows,
      stayInside: this.settings.stayInside,
      padding: this.settings.padding,
      // positions are fractions of a slice, which is not always a whole number of pixels
      frame: [img.width / slices[0], img.height / slices[1]],
      slices,
      indices,
    });

    this.positions = geometry.positions;
    this.uv = geometry.uv;
    this.index = geometry.index;

    const { scale } = this.settings;

    this.data.areaReduction =
      scale === 1
        ? geometry.areaReduction
        : 1 - (1 - geometry.areaReduction) * scale;
  }
}

type FlipbookSettings = Partial<
  Pick<Settings, "slices" | "threshold" | "filter" | "alphaColor" | "padding">
>;

/** The splits that the Rust code knows: it is given the rows that are shared, it doesn't find them. */
type BakeSplit = "optimal" | "uniform" | "grid";

/**
 * The rows that were worked out for the frames of an image, for each set of settings they depend
 * on. Every frame of a flipbook asks for the same ones, and finding them reads all the frames.
 */
const sharedRows = new WeakMap<
  SpriteImage,
  Map<string, number[] | undefined>
>();

function remember(
  img: SpriteImage,
  key: unknown[],
  find: () => number[] | undefined
) {
  // a canvas can be drawn on between two calls: its rows are found every time
  if (!isStable(img)) return find();

  let rows = sharedRows.get(img);
  if (!rows) sharedRows.set(img, (rows = new Map()));

  const id = JSON.stringify([sourceOf(img), img.width, img.height, ...key]);
  if (!rows.has(id)) rows.set(id, find());

  return rows.get(id);
}

/**
 * What the `quadSplit` and the `gridRows` of the settings come to for a sprite: the split to
 * bake with, and the rows that go with it.
 */
function getSplit(
  img: SpriteImage,
  settings: Settings
): [BakeSplit, number[] | undefined] {
  const { quadSplit, gridRows, slices, accumulateSprites } = settings;
  const flipbook = [
    slices,
    settings.threshold,
    settings.filter,
    settings.alphaColor,
    settings.padding,
  ];

  if (quadSplit === "shared") {
    // one geometry has nothing to share its cuts with
    if (slices[0] * slices[1] < 2 || accumulateSprites)
      return ["optimal", undefined];

    const { quads, quadShape, coverNextFrame } = settings;

    return [
      "grid",
      remember(
        img,
        ["shared", ...flipbook, quads, quadShape, coverNextFrame],
        () => getSharedCuts(img, settings)
      ),
    ];
  }

  if (quadSplit !== "grid") return [quadSplit, undefined];
  if (Array.isArray(gridRows)) return ["grid", gridRows];
  if (gridRows === "frame") return ["grid", undefined];

  return [
    "grid",
    remember(img, ["content", ...flipbook], () => getSolidRows(img, settings)),
  ];
}

/**
 * Makes a sprite of every frame of a flipbook, each read once, and tells when each is complete.
 */
function addFrames(
  imageOrTexture: SpriteImage | Texture,
  { slices, threshold, filter, alphaColor }: Settings,
  onFrame?: () => void
) {
  const img = toImage(imageOrTexture);

  for (let vi = 0; vi < slices[1]; vi++) {
    for (let hi = 0; hi < slices[0]; hi++) {
      const imageData = readImageData(img, slices, [hi, vi]);

      if (vi === 0 && hi === 0) beginSprite(imageData.width, imageData.height);

      addPixels(imageData, filter, threshold, alphaColor);
      onFrame?.();
    }
  }
}

/**
 * The rows [top, bottom) of the frames of a flipbook that have solid pixels in at least one of
 * them, undefined when none has any. Given as the `gridRows` of every frame, the quads of the
 * `grid` split are still the same from a frame to the next, without any of them being spent on
 * rows that are always empty.
 *
 * Every frame is read once, so this is to be called once for a flipbook and not once per frame.
 * The `padding` given to the geometries has to be given here as well, for the rows to include it.
 */
export function getSolidRows(
  img: SpriteImage | Texture,
  settings: FlipbookSettings = {}
): [number, number] | undefined {
  const all = { ...DEFAULT_SETTINGS, ...settings };

  // one sprite made of every frame
  addFrames(img, all);

  return getSpriteRows(all.padding);
}

/**
 * The rows where to cut every frame of a flipbook in `quads` stacked quads, for the quads of all
 * the frames to be the smallest: one more row than there are quads, from the first row that has
 * solid pixels in any frame to the last. Given as the `gridRows` of every frame, with the `grid`
 * split, every frame has its quads on the same rows as `getSolidRows` gives them, but the cuts are
 * where the sprites get wider or narrower instead of at equal heights.
 *
 * Every frame is read once, so this is to be called once for a flipbook and not once per frame.
 * The `quads`, `quadShape`, `padding` and `coverNextFrame` given to the geometries have to be
 * given here as well, for the rows to be the best ones for them. When there are fewer rows with
 * solid pixels than quads, or none, some of the rows are the same and the quads between them
 * have no height.
 */
export function getSharedCuts(
  img: SpriteImage | Texture,
  settings: FlipbookSettings &
    Partial<Pick<Settings, "quads" | "quadShape" | "coverNextFrame">> = {}
): number[] {
  const all = { ...DEFAULT_SETTINGS, ...settings };

  // a sprite for each frame
  addFrames(img, all, keepSprite);

  return getSharedSpriteCuts(
    all.quads,
    all.quadShape,
    all.padding,
    all.coverNextFrame
  );
}
