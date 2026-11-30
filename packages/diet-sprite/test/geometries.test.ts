import { Texture } from "three";
import { DietSpriteGeometry } from "../src/DietSpriteGeometry";
import { StackedQuadsGeometry } from "../src/StackedQuadsGeometry";
import { PolygonGenerator } from "../src/PolygonGenerator";
import { imageFromRows, Pixels } from "./helpers";

/**
 * Just enough of the DOM to read pixels back, as in the tests of the generator.
 */
class FakeImage {
  complete = true;

  constructor(public src: string, public pixels: Pixels) {}

  get width() {
    return this.pixels.width;
  }

  get height() {
    return this.pixels.height;
  }
}

/**
 * A canvas that keeps what is drawn on it, a slice of an image over what was there, so that the
 * frames of a flipbook can be drawn on top of each other.
 */
const createCanvas = () => {
  let buffer = new Uint8ClampedArray(0);
  let size = { width: 0, height: 0 };
  const clear = () => {
    buffer = new Uint8ClampedArray(size.width * size.height * 4);
  };

  const canvas = {
    get width() {
      return size.width;
    },
    set width(value: number) {
      size.width = value;
      clear();
    },
    get height() {
      return size.height;
    },
    set height(value: number) {
      size.height = value;
      clear();
    },
    getContext: () => ({
      canvas,
      clearRect: clear,
      drawImage(img: FakeImage, sx: number, sy: number) {
        const { pixels } = img;

        for (let y = 0; y < size.height; y++) {
          for (let x = 0; x < size.width; x++) {
            const from = ((sy + y) * pixels.width + sx + x) * 4;

            if (pixels.data[from + 3] > 0) {
              buffer.set(
                pixels.data.subarray(from, from + 4),
                (y * size.width + x) * 4
              );
            }
          }
        }
      },
      getImageData: () => ({
        data: buffer.slice(),
        width: size.width,
        height: size.height,
      }),
    }),
  };

  return canvas;
};

beforeAll(() => {
  Object.assign(globalThis, {
    HTMLImageElement: FakeImage,
    HTMLCanvasElement: class {},
    document: { getElementById: () => null, createElement: createCanvas },
  });
});

const createImage = (rows: string[], src = "sprite.png") =>
  new FakeImage(src, imageFromRows(rows)) as unknown as HTMLImageElement;

// two frames of 4x8 pixels, one at the top left and one at the bottom right
const flipbook = [
  "##......",
  "##......",
  "........",
  "........",
  "........",
  "........",
  "......##",
  "......##",
];

const tree = [
  "........",
  "..####..",
  "########",
  "########",
  "...##...",
  "...##...",
  "...##...",
  "........",
];

const attribute = (
  geometry: DietSpriteGeometry | StackedQuadsGeometry,
  name: string
) => Array.from(geometry.getAttribute(name).array);

describe("DietSpriteGeometry", () => {
  it("takes its settings as an object, all of them optional", () => {
    const image = createImage(tree);
    const polygon = new PolygonGenerator(image, {
      vertices: 4,
      threshold: 0.5,
    });
    const geometry = new DietSpriteGeometry(image, {
      vertices: 4,
      threshold: 0.5,
    });

    expect(attribute(geometry, "position")).toEqual(
      Array.from(polygon.positions)
    );
    expect(attribute(geometry, "uv")).toEqual(Array.from(polygon.uv));
    expect(Array.from(geometry.index!.array)).toEqual(
      Array.from(polygon.index)
    );
    expect(geometry.userData.areaReduction).toBe(polygon.data.areaReduction);
    expect(geometry.userData.reduction).toBe(polygon.data.areaReduction);

    // 8 vertices at most by default
    expect(new DietSpriteGeometry(image).vertices).toBe(8);
  });

  it("reads the image of a texture", () => {
    const image = createImage(tree);
    const texture = new Texture(image);

    expect(attribute(new DietSpriteGeometry(texture), "position")).toEqual(
      attribute(new DietSpriteGeometry(image), "position")
    );
  });

  it("makes the geometry of one frame of a flipbook, unless asked for all of them", () => {
    const image = createImage(flipbook);
    const slices: [number, number] = [2, 1];
    const ys = (geometry: DietSpriteGeometry) =>
      attribute(geometry, "position").filter((_, i) => i % 3 === 1);

    // the first frame has its pixels at the top, the second at the bottom
    const first = new DietSpriteGeometry(image, { slices, indices: [0, 0] });
    const second = new DietSpriteGeometry(image, { slices, indices: [1, 0] });

    expect(Math.min(...ys(first))).toBe(0.25);
    expect(Math.max(...ys(second))).toBe(-0.25);

    const all = new DietSpriteGeometry(image, {
      slices,
      accumulateSprites: true,
    });

    expect(Math.max(...ys(all))).toBe(0.5);
    expect(Math.min(...ys(all))).toBe(-0.5);
  });

  it("still takes its settings one after the other, with the defaults they had", () => {
    const image = createImage(flipbook);
    const slices: [number, number] = [2, 1];

    // all the frames at once by default in this form
    expect(
      attribute(
        new DietSpriteGeometry(image, 8, 0.01, slices, [1, 0]),
        "position"
      )
    ).toEqual(
      attribute(
        new DietSpriteGeometry(image, {
          slices,
          indices: [1, 0],
          accumulateSprites: true,
        }),
        "position"
      )
    );
    expect(
      attribute(
        new DietSpriteGeometry(image, 8, 0.01, slices, [1, 0], false),
        "position"
      )
    ).toEqual(
      attribute(
        new DietSpriteGeometry(image, { slices, indices: [1, 0] }),
        "position"
      )
    );
    expect(new DietSpriteGeometry(image, 5).vertices).toBe(5);

    // a place that is left empty still counts as one
    expect(
      attribute(
        // @ts-expect-error the vertices are not optional in this form
        new DietSpriteGeometry(image, undefined, 0.01, slices, [1, 0], false),
        "position"
      )
    ).toEqual(
      attribute(
        new DietSpriteGeometry(image, { slices, indices: [1, 0] }),
        "position"
      )
    );
  });

  it("passes the filter and the transparent color on", () => {
    // opaque everywhere, solid by its color only
    const pixels = imageFromRows(["####", "####", "####", "####"]);
    pixels.data.fill(0);
    for (let i = 3; i < pixels.data.length; i += 4) pixels.data[i] = 255;
    // one white pixel at the top left
    pixels.data.set([255, 255, 255, 255], 0);

    const image = new FakeImage(
      "black.png",
      pixels
    ) as unknown as HTMLImageElement;

    expect(new DietSpriteGeometry(image).userData.areaReduction).toBe(0);
    expect(
      new DietSpriteGeometry(image, { filter: "luminance", threshold: 0.5 })
        .userData.areaReduction
    ).toBe(1 - 1 / 16);
    expect(
      new DietSpriteGeometry(image, { alphaColor: [0, 0, 0] }).userData
        .areaReduction
    ).toBe(1 - 1 / 16);
  });

  it("builds again after its settings change", () => {
    const geometry = new DietSpriteGeometry(createImage(tree), {
      threshold: 0.5,
    });

    geometry.vertices = 4;
    geometry.build();

    expect(geometry.getAttribute("position").count).toBe(4);
  });
});

describe("StackedQuadsGeometry", () => {
  it("takes its settings as an object, or just the number of quads", () => {
    const image = createImage(tree);
    const polygon = new PolygonGenerator(image, {
      algorithm: "stacked-quads",
      quads: 2,
      quadShape: "trapezoid",
    });
    const geometry = new StackedQuadsGeometry(image, {
      quads: 2,
      quadShape: "trapezoid",
    });

    expect(attribute(geometry, "position")).toEqual(
      Array.from(polygon.positions)
    );
    expect(geometry.userData.areaReduction).toBe(polygon.data.areaReduction);

    expect(attribute(new StackedQuadsGeometry(image, 2), "position")).toEqual(
      attribute(new StackedQuadsGeometry(image, { quads: 2 }), "position")
    );
    expect(
      new StackedQuadsGeometry(image).getAttribute("position").count % 4
    ).toBe(0);
  });

  it("refuses settings given one after the other", () => {
    expect(
      // @ts-expect-error the form it had before it took an object
      () => new StackedQuadsGeometry(createImage(tree), 4, 0.5, [1, 1])
    ).toThrow(/as an object/);
  });

  it("gives every frame the same rows with the grid and shared splits", () => {
    const image = createImage(flipbook);
    const slices: [number, number] = [2, 1];
    const ys = (geometry: StackedQuadsGeometry) =>
      attribute(geometry, "position").filter((_, i) => i % 3 === 1);

    for (const quadSplit of ["grid", "shared"] as const) {
      const [first, second] = [0, 1].map(
        (frame) =>
          new StackedQuadsGeometry(image, {
            slices,
            indices: [frame, 0],
            quads: 2,
            quadSplit,
          })
      );

      expect(ys(second)).toEqual(ys(first));
    }
  });
});
