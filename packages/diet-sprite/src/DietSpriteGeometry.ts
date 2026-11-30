import { BufferGeometry, Texture } from "three";
import { Options, PolygonGenerator } from "./PolygonGenerator";
import { SpriteImage, toImage } from "./imageData";
import { setGeometryFromPolygon } from "./utils";

/**
 * What a `DietSpriteGeometry` can be given: the settings of a convex polygon. All of them have a
 * default, see `Settings`.
 */
export type DietSpriteOptions = Omit<
  Options,
  "algorithm" | "quads" | "quadSplit" | "quadShape" | "gridRows"
>;

/**
 * A convex polygon around the solid pixels of a sprite, with `vertices` vertices at most.
 *
 * It has `position`, `uv` and `normal` attributes and an index, and replaces a
 * `PlaneGeometry(1, 1)`. `userData.areaReduction` is the share of the image, or of the cell of a
 * flipbook, that it doesn't cover.
 *
 * ```ts
 * new DietSpriteGeometry(texture);
 * new DietSpriteGeometry(texture, { vertices: 6, padding: 1 });
 * new DietSpriteGeometry(texture, { slices: [8, 8], indices: [2, 0] });
 * ```
 */
export class DietSpriteGeometry extends BufferGeometry {
  /** The image that the geometry is made from. */
  image: SpriteImage;
  /** The largest number of vertices of the polygon. `build()` reads it. */
  vertices: number;
  /** What the geometry was made with, apart from `vertices`. `build()` reads it. */
  settings: Omit<DietSpriteOptions, "vertices">;

  /**
   * @param imageOrTexture A loaded image, a canvas, an `ImageBitmap`, or a texture that has one.
   * It throws when there are no pixels to read yet
   * @param options The settings of the polygon: `vertices` (8 by default), `threshold`, `filter`,
   * `alphaColor`, `padding`, `stayInside`, and for a flipbook `slices`, `indices`,
   * `accumulateSprites` and `coverNextFrame`
   */
  constructor(
    imageOrTexture: SpriteImage | Texture,
    options?: DietSpriteOptions
  );
  /**
   * @deprecated Give the settings as an object: `new DietSpriteGeometry(image, { vertices })`.
   * This form keeps the default it always had for `accumulateSprites`, which is `true`: with
   * `slices`, it makes one geometry that covers every frame.
   */
  constructor(
    imageOrTexture: SpriteImage | Texture,
    vertices: number,
    threshold?: number,
    slices?: [number, number],
    indices?: [number, number],
    accumulateSprites?: boolean,
    stayInside?: boolean,
    coverNextFrame?: boolean,
    padding?: number
  );
  constructor(
    imageOrTexture: SpriteImage | Texture,
    options: DietSpriteOptions | number = {},
    threshold?: number,
    slices?: [number, number],
    indices?: [number, number],
    accumulateSprites = true,
    stayInside?: boolean,
    coverNextFrame?: boolean,
    padding?: number
  ) {
    super();

    this.image = toImage(imageOrTexture);

    // the arguments one after the other, as they were before there were this many
    const { vertices = 8, ...settings }: DietSpriteOptions =
      typeof options !== "object" || arguments.length > 2
        ? withoutUndefined({
            vertices: typeof options === "number" ? options : undefined,
            threshold,
            slices,
            indices,
            accumulateSprites,
            stayInside,
            coverNextFrame,
            padding,
          })
        : options;

    this.vertices = vertices;
    this.settings = settings;

    this.build();
  }

  /**
   * Makes the attributes again from `image`, `vertices` and `settings`.
   */
  build() {
    const polygon = new PolygonGenerator(this.image, {
      ...this.settings,
      vertices: this.vertices,
      algorithm: "convex-hull",
    });

    setGeometryFromPolygon(this, polygon);
  }
}

/** The settings that were given, without the ones that were left out. */
function withoutUndefined<T extends object>(settings: T): Partial<T> {
  return Object.fromEntries(
    Object.entries(settings).filter(([, value]) => value !== undefined)
  ) as Partial<T>;
}
