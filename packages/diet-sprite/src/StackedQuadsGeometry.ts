import { BufferGeometry, Texture } from "three";
import { Options, PolygonGenerator } from "./PolygonGenerator";
import { SpriteImage, toImage } from "./imageData";
import { setGeometryFromPolygon } from "./utils";

/**
 * What a `StackedQuadsGeometry` can be given: the settings of stacked quads. All of them have a
 * default, see `Settings`.
 */
export type StackedQuadsOptions = Omit<
  Options,
  "algorithm" | "vertices" | "stayInside"
>;

/**
 * A geometry made of quads stacked on top of each other, each as wide as the sprite is at its
 * height. It follows tall and concave sprites, like trees, closer than a convex polygon can.
 *
 * With `quadShape` set to `trapezoid`, the left and right sides of the quads lean to follow the
 * sprite: the same number of vertices, around less of what is not the sprite.
 *
 * With the `grid` and `shared` splits, the quads are on the same rows for every frame of a
 * flipbook, and only their width changes from a frame to the next.
 *
 * It has `position`, `uv` and `normal` attributes and an index, and replaces a
 * `PlaneGeometry(1, 1)`. `userData.areaReduction` is the share of the image, or of the cell of a
 * flipbook, that it doesn't cover.
 *
 * ```ts
 * new StackedQuadsGeometry(texture);
 * new StackedQuadsGeometry(texture, { quads: 6, quadShape: "trapezoid" });
 * new StackedQuadsGeometry(texture, { slices: [8, 8], indices: [2, 0], quadSplit: "shared" });
 * ```
 */
export class StackedQuadsGeometry extends BufferGeometry {
  /** The image that the geometry is made from. */
  image: SpriteImage;
  /** What the geometry was made with. `build()` reads it. */
  settings: StackedQuadsOptions;

  /**
   * @param imageOrTexture A loaded image, a canvas, an `ImageBitmap`, or a texture that has one.
   * It throws when there are no pixels to read yet
   * @param options The settings of the quads: `quads` (8 by default), `quadShape`, `quadSplit`,
   * `gridRows`, `threshold`, `filter`, `alphaColor`, `padding`, and for a flipbook `slices`,
   * `indices`, `accumulateSprites` and `coverNextFrame`. A number is the number of quads
   */
  constructor(
    imageOrTexture: SpriteImage | Texture,
    options: StackedQuadsOptions | number = {}
  ) {
    super();

    if (arguments.length > 2) {
      throw new Error(
        "diet-sprite: StackedQuadsGeometry takes its settings as an object, " +
          "`new StackedQuadsGeometry(image, { quads, quadSplit, slices, indices })`, " +
          "not one after the other."
      );
    }

    this.image = toImage(imageOrTexture);
    this.settings = typeof options === "number" ? { quads: options } : options;

    this.build();
  }

  /**
   * Makes the attributes again from `image` and `settings`.
   */
  build() {
    const polygon = new PolygonGenerator(this.image, {
      ...this.settings,
      algorithm: "stacked-quads",
    });

    setGeometryFromPolygon(this, polygon);
  }
}
