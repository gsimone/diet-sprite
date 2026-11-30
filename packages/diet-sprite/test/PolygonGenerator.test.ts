import {
  PolygonGenerator,
  getSharedCuts,
  getSolidRows,
} from "../src/PolygonGenerator";
import { checkPointLuminance } from "../src/filters";
import { createRandom, imageFromRows, Pixels, randomImage } from "./helpers";

/**
 * Just enough of the DOM to read pixels back: drawing remembers which part of which image was
 * drawn, and getImageData returns that part.
 */
let draws = 0;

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

const createCanvas = () => {
  let source: { img: FakeImage; sx: number; sy: number };

  const canvas = {
    width: 0,
    height: 0,
    getContext: () => ({
      canvas,
      drawImage(img: FakeImage, sx: number, sy: number) {
        draws++;
        source = { img, sx, sy };
      },
      getImageData(_x: number, _y: number, width: number, height: number) {
        const { pixels } = source.img;
        const data = new Uint8ClampedArray(width * height * 4);

        for (let y = 0; y < height; y++) {
          const from = ((source.sy + y) * pixels.width + source.sx) * 4;
          data.set(pixels.data.subarray(from, from + width * 4), y * width * 4);
        }

        return { data, width, height };
      },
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

/**
 * Twice the signed area of every triangle, positive when it is counter clockwise.
 */
const getWindings = ({ positions, index }: PolygonGenerator) => {
  const windings = [];

  for (let i = 0; i < index.length; i += 3) {
    const [ax, ay, bx, by, cx, cy] = [0, 1, 2].flatMap((v) => [
      positions[index[i + v] * 3],
      positions[index[i + v] * 3 + 1],
    ]);

    windings.push((bx - ax) * (cy - ay) - (by - ay) * (cx - ax));
  }

  return windings;
};

/**
 * The convex shapes of a geometry, in pixels of the image: the polygon itself, or each quad.
 */
const getShapes = (
  { positions }: PolygonGenerator,
  { width, height }: { width: number; height: number },
  quads: boolean
) => {
  const points = Array.from({ length: positions.length / 3 }, (_, i) => [
    (positions[i * 3] + 0.5) * width,
    (0.5 - positions[i * 3 + 1]) * height,
  ]);

  if (!quads) return points.length ? [points] : [];

  // top left, top right, bottom left, bottom right
  return Array.from({ length: points.length / 4 }, (_, i) =>
    [0, 1, 3, 2].map((corner) => points[i * 4 + corner])
  );
};

/**
 * Tells if a point is in a convex shape, give or take what 32 bit positions lose.
 */
const isInside = (shape: number[][], [x, y]: number[]) => {
  let side = 0;

  for (let i = 0; i < shape.length; i++) {
    const [ax, ay] = shape[i];
    const [bx, by] = shape[(i + 1) % shape.length];
    const length = Math.hypot(bx - ax, by - ay);

    if (length < 1e-9) continue;

    const distance = ((bx - ax) * (y - ay) - (by - ay) * (x - ax)) / length;

    if (Math.abs(distance) < 1e-4) continue;
    if (side !== 0 && Math.sign(distance) !== side) return false;

    side = Math.sign(distance);
  }

  return true;
};

/**
 * The first pixel over the alpha threshold whose square is not entirely in one of the shapes.
 */
const getUncoveredPixel = (
  shapes: number[][][],
  { data, width, height }: Pixels,
  threshold: number
) => {
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (!(data[(y * width + x) * 4 + 3] / 255 > threshold)) continue;

      const corners = [
        [x, y],
        [x + 1, y],
        [x, y + 1],
        [x + 1, y + 1],
      ];

      if (!shapes.some((shape) => corners.every((c) => isInside(shape, c))))
        return [x, y];
    }
  }

  return undefined;
};

describe("PolygonGenerator", () => {
  it("generates a convex polygon around the sprite by default", () => {
    const polygon = new PolygonGenerator(
      createImage(tree),
      { threshold: 0.5 },
      4
    );

    expect(polygon.positions).toHaveLength(4 * 3);
    expect(polygon.index).toHaveLength(2 * 3);
    expect(polygon.data.areaReduction).toBeGreaterThan(0);
    expect(getWindings(polygon).every((winding) => winding > 0)).toBe(true);
  });

  it("covers the pixels entirely without leaving the sprite", () => {
    // a diamond: with four vertices its sides would meet far outside of the image
    const diamond = [
      "...##...",
      "..####..",
      ".######.",
      "########",
      "########",
      ".######.",
      "..####..",
      "...##...",
    ];

    for (const vertices of [4, 5, 6, 8]) {
      const { positions } = new PolygonGenerator(
        createImage(diamond),
        { threshold: 0.5 },
        vertices
      );

      expect(positions.length / 3).toBeLessThanOrEqual(vertices);
      expect(positions.every((v) => Math.abs(v) <= 0.5)).toBe(true);

      // the polygon reaches the four sides of the image, where the diamond has pixels
      for (const axis of [0, 1]) {
        const values = Array.from(positions).filter((_, i) => i % 3 === axis);

        expect(Math.min(...values)).toBe(-0.5);
        expect(Math.max(...values)).toBe(0.5);
      }
    }
  });

  it("can leave the sprite when it doesn't have to stay inside", () => {
    const diamond = [
      "...##...",
      "..####..",
      ".######.",
      "########",
      "########",
      ".######.",
      "..####..",
      "...##...",
    ];
    const generate = (stayInside: boolean) =>
      new PolygonGenerator(
        createImage(diamond),
        { threshold: 0.5, stayInside },
        4
      );

    const inside = generate(true);
    const outside = generate(false);

    expect(inside.positions.every((v) => Math.abs(v) <= 0.5)).toBe(true);
    expect(outside.positions.some((v) => Math.abs(v) > 0.5)).toBe(true);

    // the polygon is smaller when it is free to go around the corners of the image
    expect(outside.data.areaReduction).toBeGreaterThan(
      inside.data.areaReduction
    );
  });

  it("generates a triangle around the sprite with three vertices", () => {
    const polygon = new PolygonGenerator(
      createImage(tree),
      { threshold: 0.5 },
      3
    );

    expect(polygon.positions).toHaveLength(3 * 3);
    expect(Array.from(polygon.index).sort()).toEqual([0, 1, 2]);
    expect(getWindings(polygon).every((winding) => winding > 0)).toBe(true);

    // out of the image, and still around every pixel of the sprite
    expect(polygon.positions.some((v) => Math.abs(v) > 0.5)).toBe(true);
    expect(
      getUncoveredPixel(
        getShapes(polygon, { width: 8, height: 8 }, false),
        imageFromRows(tree),
        0.5
      )
    ).toBeUndefined();

    // the smallest there is: along the top of the crown, and along the two slopes that go
    // from its sides to the foot of the trunk, which meet under the image. 14 pixels wide and
    // 7 tall, where the triangle with three equal sides that used to be made was larger than
    // the image
    expect(polygon.data.areaReduction).toBeCloseTo(1 - 49 / 64, 6);
  });

  it("makes a triangle when it is asked for fewer vertices than a polygon has", () => {
    const generate = (vertices: number) =>
      new PolygonGenerator(createImage(tree), { threshold: 0.5 }, vertices);
    const triangle = generate(3);

    for (const vertices of [2, 1, 0, -4, 2.9, NaN]) {
      const polygon = generate(vertices);

      expect(polygon.positions).toHaveLength(3 * 3);
      expect(Array.from(polygon.positions)).toEqual(
        Array.from(triangle.positions)
      );
      expect(Array.from(polygon.index)).toEqual(Array.from(triangle.index));
    }
  });

  it("finds the smallest polygon with its sides along the sprite", () => {
    // collapsing the edges of the hull one at a time, each time the cheapest, ends on 56 of
    // the 64 pixels of this image. The best four sides to keep are not the last four left: the
    // top, the left, the bottom and the slope on the right only take 48
    const polygon = new PolygonGenerator(
      createImage([
        ".######.",
        ".######.",
        "######..",
        "######..",
        "#####...",
        "####....",
        "###.....",
        "###.....",
      ]),
      { threshold: 0.5 },
      4
    );

    // prettier-ignore
    expect(Array.from(polygon.positions, (v) => v + 0)).toEqual([
      0.5, 0.5, 0,   -0.5, 0.5, 0,   -0.5, -0.5, 0,   0, -0.5, 0,
    ]);
    expect(polygon.data.areaReduction).toBe(1 - 48 / 64);
    expect(getWindings(polygon).every((winding) => winding > 0)).toBe(true);
  });

  it("covers every solid pixel, whatever the sprite and the geometry", () => {
    const random = createRandom(7);

    for (let i = 0; i < 150; i++) {
      const pixels = randomImage(random, 40);
      const image = new FakeImage(
        `random-${i}.png`,
        pixels
      ) as unknown as HTMLImageElement;

      for (const vertices of [3, 4, 5, 8]) {
        for (const stayInside of [true, false]) {
          const polygon = new PolygonGenerator(
            image,
            { threshold: 0.5, stayInside },
            vertices
          );

          expect(polygon.positions.length / 3).toBeLessThanOrEqual(vertices);
          expect(
            getUncoveredPixel(getShapes(polygon, pixels, false), pixels, 0.5)
          ).toBeUndefined();

          if (stayInside && vertices > 3)
            expect(
              polygon.positions.every((v) => Math.abs(v) <= 0.5 + 1e-6)
            ).toBe(true);
        }
      }

      for (const quadShape of ["rectangle", "trapezoid"] as const) {
        for (const quadSplit of ["optimal", "uniform", "grid"] as const) {
          const polygon = new PolygonGenerator(
            image,
            {
              threshold: 0.5,
              algorithm: "stacked-quads",
              quads: 3,
              quadSplit,
              quadShape,
            },
            0
          );

          expect(polygon.positions.length / 3).toBeLessThanOrEqual(3 * 4);
          expect(
            getUncoveredPixel(getShapes(polygon, pixels, true), pixels, 0.5)
          ).toBeUndefined();
          expect(
            polygon.positions.every((v) => Math.abs(v) <= 0.5 + 1e-6)
          ).toBe(true);
        }
      }
    }
  });

  it("tells solid pixels by what the filter measures", () => {
    // a white square on opaque black, with a red pixel beside it
    const { data, width, height } = imageFromRows([
      "....",
      ".##.",
      ".##.",
      "....",
    ]);

    for (let i = 3; i < data.length; i += 4) data[i] = 255;
    data.set([255, 0, 0, 255], (1 * width + 3) * 4);

    const image = new FakeImage("colors.png", {
      data,
      width,
      height,
    }) as unknown as HTMLImageElement;
    const xs = (settings: object) => {
      const { positions } = new PolygonGenerator(
        image,
        { algorithm: "stacked-quads", quads: 1, ...settings },
        0
      );
      return [positions[0], positions[3]].map((x) => x + 0);
    };

    // every pixel is opaque
    expect(xs({ filter: "alpha", threshold: 0.5 })).toEqual([-0.5, 0.5]);
    // only the white ones are bright
    expect(xs({ filter: "luminance", threshold: 0.5 })).toEqual([-0.25, 0.25]);
    expect(xs({ filter: checkPointLuminance, threshold: 0.5 })).toEqual([
      -0.25, 0.25,
    ]);
    // red is a third of white
    expect(xs({ filter: "value", threshold: 0.2 })).toEqual([-0.25, 0.5]);
    expect(xs({ filter: "value", threshold: 0.4 })).toEqual([-0.25, 0.25]);
    // black is the color that is never solid
    expect(
      xs({ filter: "alpha", threshold: 0.1, alphaColor: [0, 0, 0] })
    ).toEqual([-0.25, 0.5]);
  });

  it("generates stacked quads", () => {
    const polygon = new PolygonGenerator(
      createImage(tree),
      { threshold: 0.5, algorithm: "stacked-quads", quads: 2 },
      0
    );

    // adding 0 turns the -0 left by flipping the y axis into 0
    // prettier-ignore
    expect(Array.from(polygon.positions, (v) => v + 0)).toEqual([
      // the crown: top left, top right, bottom left, bottom right
      -0.5, 0.375, 0,   0.5, 0.375, 0,   -0.5, 0, 0,   0.5, 0, 0,
      // the trunk
      -0.125, 0, 0,   0.125, 0, 0,   -0.125, -0.375, 0,   0.125, -0.375, 0,
    ]);
    // prettier-ignore
    expect(Array.from(polygon.uv)).toEqual([
      0, 0.875,   1, 0.875,   0, 0.5,   1, 0.5,
      0.375, 0.5,   0.625, 0.5,   0.375, 0.125,   0.625, 0.125,
    ]);
    expect(Array.from(polygon.index)).toEqual([
      0, 2, 3, 0, 3, 1, 4, 6, 7, 4, 7, 5,
    ]);
    expect(getWindings(polygon).every((winding) => winding > 0)).toBe(true);

    // 8x3 pixels for the crown and 2x3 for the trunk, out of 8x8
    expect(polygon.data.areaReduction).toBe(1 - 30 / 64);
  });

  it("generates quads whose sides lean with the trapezoid shape", () => {
    // stairs that go down to the right
    const stairs = [
      "#.......",
      "#.......",
      "##......",
      "##......",
      "###.....",
      "###.....",
      "####....",
      "####....",
    ];
    const generate = (settings: object, rows = stairs) =>
      new PolygonGenerator(
        createImage(rows),
        { threshold: 0.5, algorithm: "stacked-quads", quads: 1, ...settings },
        0
      );

    // a rectangle is as wide as the last step all the way up
    const rectangle = generate({});
    const trapezoid = generate({ quadShape: "trapezoid" });

    expect(rectangle.data.areaReduction).toBe(1 - 32 / 64);

    // the same four vertices, the right side going through the corner of every step: a
    // pixel wide at the top and five at the bottom, for the 20 pixels of the sprite
    // prettier-ignore
    expect(Array.from(trapezoid.positions, (v) => v + 0)).toEqual([
      -0.5, 0.5, 0,   -0.375, 0.5, 0,   -0.5, -0.5, 0,   0.125, -0.5, 0,
    ]);
    // prettier-ignore
    expect(Array.from(trapezoid.uv)).toEqual([
      0, 1,   0.125, 1,   0, 0,   0.625, 0,
    ]);
    expect(Array.from(trapezoid.index)).toEqual([0, 2, 3, 0, 3, 1]);
    expect(getWindings(trapezoid).every((winding) => winding > 0)).toBe(true);
    expect(trapezoid.data.areaReduction).toBe(1 - 24 / 64);

    // around the tree, the crown gets its slopes and the trunk stays a rectangle
    const tall = generate({ quads: 2, quadShape: "trapezoid" }, tree);

    // prettier-ignore
    expect(Array.from(tall.positions, (v) => v + 0)).toEqual([
      -0.5, 0.375, 0,   0.5, 0.375, 0,   -0.5, 0, 0,   0.5, 0, 0,
      -0.125, 0, 0,   0.125, 0, 0,   -0.125, -0.375, 0,   0.125, -0.375, 0,
    ]);

    // and the grid still has all of its quads, on the same rows
    const grid = generate({
      quads: 4,
      quadSplit: "grid",
      quadShape: "trapezoid",
    });
    const ys = Array.from(grid.positions, (v) => v + 0).filter(
      (_, i) => i % 3 === 1
    );

    // prettier-ignore
    expect(ys).toEqual([
      0.5, 0.5, 0.25, 0.25,   0.25, 0.25, 0, 0,   0, 0, -0.25, -0.25,   -0.25, -0.25, -0.5, -0.5,
    ]);

    // where the quads are never larger than the rectangles on the same rows
    for (const quads of [1, 2, 4]) {
      const settings = { quads, quadSplit: "grid" };

      expect(
        generate({ ...settings, quadShape: "trapezoid" }).data.areaReduction
      ).toBeGreaterThanOrEqual(generate(settings).data.areaReduction);
    }

    expect(
      generate({ quadSplit: "grid", quadShape: "trapezoid" }).data.areaReduction
    ).toBe(1 - 24 / 64);
  });

  it("maps the uvs of a slice to its place in the atlas", () => {
    const atlas = ["....##..", "....##..", "........", "........"];

    const polygon = new PolygonGenerator(
      createImage(atlas),
      {
        threshold: 0.5,
        slices: [2, 2],
        indices: [1, 0],
        algorithm: "stacked-quads",
      },
      0
    );

    // prettier-ignore
    expect(Array.from(polygon.positions)).toEqual([
      -0.5, 0.5, 0,   0, 0.5, 0,   -0.5, -0.5, 0,   0, -0.5, 0,
    ]);
    // prettier-ignore
    expect(Array.from(polygon.uv)).toEqual([
      0.5, 1,   0.75, 1,   0.5, 0.5,   0.75, 0.5,
    ]);
  });

  it("always has the same quads with the grid split", () => {
    const sprites = [
      tree,
      [
        "........",
        "........",
        "........",
        "........",
        "...##...",
        "........",
        "........",
        "........",
      ],
    ];

    const [first, second] = sprites.map(
      (rows) =>
        new PolygonGenerator(
          createImage(rows),
          {
            threshold: 0.5,
            algorithm: "stacked-quads",
            quads: 4,
            quadSplit: "grid",
            // the height of the image, whatever is in it: they are two images
            gridRows: "frame",
          },
          0
        )
    );

    expect(first.positions).toHaveLength(4 * 4 * 3);
    expect(second.positions).toHaveLength(4 * 4 * 3);
    expect(Array.from(second.index)).toEqual(Array.from(first.index));

    // the same rows for both sprites, only x changes
    const ys = ({ positions }: PolygonGenerator) =>
      Array.from(positions)
        .filter((_, i) => i % 3 === 1)
        .map((y) => y + 0);

    expect(ys(second)).toEqual(ys(first));
    expect(ys(first).slice(0, 8)).toEqual([
      0.5, 0.5, 0.25, 0.25, 0.25, 0.25, 0, 0,
    ]);
  });

  it("fits the grid to the rows that the frames of a flipbook use", () => {
    // two frames of 4x8 pixels: nothing in the 4 rows at the top of either, then one after the other
    const flipbook = [
      "........",
      "........",
      "........",
      "........",
      ".##.....",
      ".##.....",
      "......#.",
      "......#.",
    ];
    const image = createImage(flipbook);
    const settings = { threshold: 0.5, slices: [2, 1] as [number, number] };

    const gridRows = getSolidRows(image, settings);

    expect(gridRows).toEqual([4, 8]);
    expect(getSolidRows(createImage(["....", "...."]))).toBeUndefined();

    const generate = (
      indices: [number, number],
      rows?: [number, number] | "frame"
    ) =>
      new PolygonGenerator(image, {
        ...settings,
        indices,
        algorithm: "stacked-quads",
        quads: 2,
        quadSplit: "grid",
        gridRows: rows,
      });

    const ys = ({ positions }: PolygonGenerator) =>
      Array.from(positions)
        .filter((_, i) => i % 3 === 1)
        .map((y) => y + 0);

    // over the whole frame the first of the two quads is on the empty rows
    expect(ys(generate([0, 0], "frame"))).toEqual([
      0.5, 0.5, 0, 0, 0, 0, -0.5, -0.5,
    ]);
    expect(generate([0, 0], "frame").data.areaReduction).toBe(0.75);

    // the rows that are used are the ones of the grid when it is not given any
    expect(ys(generate([0, 0]))).toEqual(ys(generate([0, 0], gridRows)));
    expect(ys(generate([1, 0]))).toEqual(ys(generate([1, 0], gridRows)));

    // over the rows that are used both quads are, and they are the same for both frames
    const first = generate([0, 0], gridRows);
    const second = generate([1, 0], gridRows);

    expect(ys(first)).toEqual([0, 0, -0.25, -0.25, -0.25, -0.25, -0.5, -0.5]);
    expect(ys(second)).toEqual(ys(first));
    expect(first.data.areaReduction).toBe(0.875);
    expect(second.data.areaReduction).toBe(0.9375);
  });

  it("finds the rows of a flipbook from a texture as well", () => {
    const image = createImage(["........", "........", ".##.....", "......#."]);
    const settings = { threshold: 0.5, slices: [2, 1] as [number, number] };
    // what a texture of three.js is, as far as the package looks
    const texture = { image } as unknown as import("three").Texture;

    expect(getSolidRows(texture, settings)).toEqual([2, 4]);
    expect(getSolidRows(texture, settings)).toEqual(
      getSolidRows(image, settings)
    );
    expect(getSharedCuts(texture, { ...settings, quads: 2 })).toEqual(
      getSharedCuts(image, { ...settings, quads: 2 })
    );
  });

  it("cuts every frame of a flipbook on the same rows, where they are the smallest", () => {
    // two frames of 6x8 pixels: a wide head over a thin leg, which is not on the same side
    const flipbook = [
      "............",
      "######.#####",
      "######.#####",
      "#..........#",
      "#..........#",
      "#..........#",
      "#..........#",
      "............",
    ];
    const image = createImage(flipbook);
    const settings = {
      threshold: 0.5,
      slices: [2, 1] as [number, number],
      algorithm: "stacked-quads" as const,
      quads: 2,
      quadSplit: "grid" as const,
    };
    const generate = (indices: [number, number], gridRows?: number[]) =>
      new PolygonGenerator(image, { ...settings, indices, gridRows }, 0);
    const ys = ({ positions }: PolygonGenerator) =>
      Array.from(positions)
        .filter((_, i) => i % 3 === 1)
        .map((y) => y + 0);
    const area = (polygons: PolygonGenerator[]) =>
      polygons.reduce((sum, p) => sum + (1 - p.data.areaReduction) * 48, 0);

    // the head has two rows and the leg four: equal quads have a row of the leg with the head
    const rows = getSolidRows(image, settings);
    const equal = [generate([0, 0], rows), generate([1, 0], rows)];

    expect(rows).toEqual([1, 7]);
    expect(area(equal)).toBe(18 + 3 + 15 + 3);

    // one row more than there are quads, under the head
    const cuts = getSharedCuts(image, settings);
    const shared = [generate([0, 0], cuts), generate([1, 0], cuts)];

    expect(cuts).toEqual([1, 3, 7]);
    expect(area(shared)).toBe(12 + 4 + 10 + 4);

    for (const polygon of shared) {
      // two quads each, on the same rows whatever the frame
      expect(polygon.positions).toHaveLength(2 * 4 * 3);
      expect(Array.from(polygon.index)).toEqual(Array.from(shared[0].index));
      expect(ys(polygon)).toEqual([
        0.375, 0.375, 0.125, 0.125, 0.125, 0.125, -0.375, -0.375,
      ]);
      expect(getWindings(polygon).every((winding) => winding > 0)).toBe(true);
    }

    // a quad between each row and the next, however many `quads` says
    const three = new PolygonGenerator(
      image,
      { ...settings, quads: 7, gridRows: [0, 1, 3, 8] },
      0
    );

    expect(ys(three)).toEqual([
      0.5, 0.5, 0.375, 0.375, 0.375, 0.375, 0.125, 0.125, 0.125, 0.125, -0.5,
      -0.5,
    ]);

    // the other splits don't look at the rows
    expect(
      ys(
        new PolygonGenerator(
          image,
          { ...settings, quadSplit: "uniform", gridRows: cuts },
          0
        )
      )
    ).toEqual([0.375, 0.375, 0, 0, 0, 0, -0.375, -0.375]);

    // leaning quads have their own best rows, and so have padded ones
    const leaning = { ...settings, quadShape: "trapezoid" as const };

    expect(getSharedCuts(image, leaning)).toEqual([1, 3, 7]);
    expect(getSharedCuts(image, { ...settings, padding: 1 })).toEqual([
      0, 4, 8,
    ]);
    expect(getSharedCuts(image, { ...settings, quads: 1 })).toEqual([1, 7]);

    // as many rows as asked for when there is nothing to cut, or not enough
    expect(getSharedCuts(createImage(["....", "...."]), settings)).toEqual([
      0, 0, 0,
    ]);
    expect(getSharedCuts(image, { ...settings, quads: 9 })).toHaveLength(10);
  });

  it("covers every frame of a flipbook that is cut on shared rows", () => {
    const random = createRandom(11);

    for (let i = 0; i < 40; i++) {
      // two frames next to each other
      const frames = [randomImage(random, 24), randomImage(random, 24)];
      const width = Math.max(frames[0].width, frames[1].width);
      const height = Math.max(frames[0].height, frames[1].height);
      const data = new Uint8ClampedArray(width * 2 * height * 4);

      frames.forEach((frame, f) => {
        for (let y = 0; y < frame.height; y++) {
          data.set(
            frame.data.subarray(y * frame.width * 4, (y + 1) * frame.width * 4),
            (y * width * 2 + f * width) * 4
          );
        }
      });

      const atlas = { data, width: width * 2, height };
      const image = new FakeImage(
        `flipbook-${i}.png`,
        atlas
      ) as unknown as HTMLImageElement;

      for (const quadShape of ["rectangle", "trapezoid"] as const) {
        for (const coverNextFrame of [false, true]) {
          const settings = {
            threshold: 0.3,
            slices: [2, 1] as [number, number],
            algorithm: "stacked-quads" as const,
            quads: 1 + (i % 5),
            quadSplit: "grid" as const,
            quadShape,
            coverNextFrame,
          };
          const gridRows = getSharedCuts(image, settings);

          expect(gridRows).toHaveLength(settings.quads + 1);
          expect([...gridRows].sort((a, b) => a - b)).toEqual(gridRows);

          for (const f of [0, 1]) {
            const polygon = new PolygonGenerator(
              image,
              { ...settings, indices: [f, 0], gridRows },
              0
            );
            const shapes = getShapes(polygon, { width, height }, true);

            expect(polygon.positions).toHaveLength(settings.quads * 4 * 3);
            expect(polygon.positions.every((v) => Math.abs(v) <= 0.5)).toBe(
              true
            );

            // its own pixels, and the ones of the other frame when it covers it
            for (const covered of coverNextFrame ? [0, 1] : [f]) {
              const pixels = {
                width,
                height,
                data: new Uint8ClampedArray(width * height * 4),
              };

              for (let y = 0; y < height; y++) {
                const from = (y * width * 2 + covered * width) * 4;

                pixels.data.set(
                  data.subarray(from, from + width * 4),
                  y * width * 4
                );
              }

              expect(getUncoveredPixel(shapes, pixels, 0.3)).toBeUndefined();
            }
          }
        }
      }
    }
  });

  it("shares the cuts between the frames with the shared split", () => {
    // two frames of 4x8 pixels
    const flipbook = [
      "........",
      "..##....",
      ".####.#.",
      ".####.#.",
      "..##..#.",
      "......#.",
      ".....###",
      "........",
    ];
    const image = createImage(flipbook);
    const settings = {
      threshold: 0.5,
      slices: [2, 1] as [number, number],
      algorithm: "stacked-quads" as const,
      quads: 2,
    };

    for (const quadShape of ["rectangle", "trapezoid"] as const) {
      const gridRows = getSharedCuts(image, { ...settings, quadShape });

      for (const indices of [
        [0, 0],
        [1, 0],
      ] as [number, number][]) {
        const shared = new PolygonGenerator(image, {
          ...settings,
          quadShape,
          indices,
          quadSplit: "shared",
        });
        const byHand = new PolygonGenerator(image, {
          ...settings,
          quadShape,
          indices,
          quadSplit: "grid",
          gridRows,
        });

        expect(Array.from(shared.positions)).toEqual(
          Array.from(byHand.positions)
        );
      }
    }

    // one geometry has nothing to share its cuts with: a sprite, or all the frames at once
    const alone = { threshold: 0.5, algorithm: "stacked-quads" as const };
    const sprite = createImage(tree);

    expect(
      Array.from(
        new PolygonGenerator(sprite, { ...alone, quadSplit: "shared" })
          .positions
      )
    ).toEqual(
      Array.from(
        new PolygonGenerator(sprite, { ...alone, quadSplit: "optimal" })
          .positions
      )
    );
    expect(
      Array.from(
        new PolygonGenerator(image, {
          ...settings,
          accumulateSprites: true,
          quadSplit: "shared",
        }).positions
      )
    ).toEqual(
      Array.from(
        new PolygonGenerator(image, {
          ...settings,
          accumulateSprites: true,
          quadSplit: "optimal",
        }).positions
      )
    );
  });

  it("takes the vertices with the other settings, or after them as before", () => {
    const image = createImage(tree);
    const positions = (polygon: PolygonGenerator) =>
      Array.from(polygon.positions);

    const four = new PolygonGenerator(image, { vertices: 4 });

    expect(four.vertices).toBe(4);
    expect(four.positions).toHaveLength(4 * 3);
    expect(positions(new PolygonGenerator(image, {}, 4))).toEqual(
      positions(four)
    );
    expect(positions(new PolygonGenerator(image, { vertices: 6 }, 4))).toEqual(
      positions(four)
    );

    // 8 by default
    expect(new PolygonGenerator(image).vertices).toBe(8);
  });

  it("says that an image has not loaded instead of making an empty geometry", () => {
    const loading = { width: 0, height: 0, complete: false, src: "" };

    expect(
      () => new PolygonGenerator(loading as unknown as HTMLImageElement)
    ).toThrow(/still loading/);
    expect(
      () =>
        new PolygonGenerator({
          image: undefined,
        } as unknown as HTMLImageElement)
    ).toThrow(/still loading/);
    expect(() => getSolidRows(loading as unknown as HTMLImageElement)).toThrow(
      /still loading/
    );
  });

  it("puts the rows of a grid back in the image, in order", () => {
    const generate = (gridRows: number[]) =>
      new PolygonGenerator(
        createImage(tree),
        {
          threshold: 0.5,
          algorithm: "stacked-quads",
          quads: 2,
          quadSplit: "grid",
          gridRows,
        },
        0
      );
    const ys = ({ positions }: PolygonGenerator) =>
      Array.from(positions)
        .filter((_, i) => i % 3 === 1)
        .map((y) => y + 0);

    // out of the image, and going back up: each row is at least the one before
    expect(ys(generate([-3, 4, 2, 50]))).toEqual([
      0.5, 0.5, 0, 0, 0, 0, 0, 0, 0, 0, -0.5, -0.5,
    ]);
    expect(ys(generate([6, 2]))).toEqual([
      -0.25, -0.25, -0.25, -0.25, -0.25, -0.25, -0.25, -0.25,
    ]);
    expect(ys(generate([NaN, 4.7, Infinity]))).toEqual([
      0.5, 0.5, 0, 0, 0, 0, -0.5, -0.5,
    ]);
    expect(ys(generate([2, Infinity]))).toEqual([
      0.25, 0.25, -0.125, -0.125, -0.125, -0.125, -0.5, -0.5,
    ]);
  });

  it("leaves pixels around the sprite when it is padded", () => {
    // a square of 2x2 pixels in the middle of 8x8, and one in a corner
    const middle = [
      "........",
      "........",
      "........",
      "...##...",
      "...##...",
      "........",
      "........",
      "........",
    ];
    const corner = [
      "##......",
      "##......",
      "........",
      "........",
      "........",
      "........",
      "........",
      "........",
    ];
    const generate = (
      rows: string[],
      padding: number,
      algorithm: "convex-hull" | "stacked-quads"
    ) =>
      new PolygonGenerator(
        createImage(rows),
        { threshold: 0.5, padding, algorithm, quads: 1 },
        4
      );

    const bounds = ({ positions }: PolygonGenerator) => {
      const xs = Array.from(positions).filter((_, i) => i % 3 === 0);
      const ys = Array.from(positions).filter((_, i) => i % 3 === 1);
      // adding 0 turns the -0 left by flipping the y axis into 0
      return [
        Math.min(...xs),
        Math.max(...xs),
        Math.min(...ys),
        Math.max(...ys),
      ].map((v) => v + 0);
    };

    for (const algorithm of ["convex-hull", "stacked-quads"] as const) {
      // 2 pixels of 8 wide, then 2 more on each side
      expect(bounds(generate(middle, 0, algorithm))).toEqual([
        -0.125, 0.125, -0.125, 0.125,
      ]);
      expect(bounds(generate(middle, 2, algorithm))).toEqual([
        -0.375, 0.375, -0.375, 0.375,
      ]);

      // only towards the inside when the sprite is against the border
      expect(bounds(generate(corner, 2, algorithm))).toEqual([-0.5, 0, 0, 0.5]);
    }

    // the rows of a grid include the padding too
    expect(getSolidRows(createImage(middle), { threshold: 0.5 })).toEqual([
      3, 5,
    ]);
    expect(
      getSolidRows(createImage(middle), { threshold: 0.5, padding: 2 })
    ).toEqual([1, 7]);
    expect(
      getSolidRows(createImage(corner), { threshold: 0.5, padding: 2 })
    ).toEqual([0, 4]);
  });

  it("covers the next frame of a flipbook when asked to", () => {
    // two frames side by side: a bar on the left of the first, on the right of the second
    const flipbook = ["#......#", "#......#", "#......#", "#......#"];
    const generate = (indices: [number, number], coverNextFrame: boolean) =>
      new PolygonGenerator(
        createImage(flipbook),
        {
          threshold: 0.5,
          slices: [2, 1],
          indices,
          algorithm: "stacked-quads",
          quads: 1,
          coverNextFrame,
        },
        0
      );

    const xs = ({ positions }: PolygonGenerator) =>
      Array.from(positions).filter((_, i) => i % 3 === 0);

    expect(xs(generate([0, 0], false))).toEqual([-0.5, -0.25, -0.5, -0.25]);
    expect(xs(generate([1, 0], false))).toEqual([0.25, 0.5, 0.25, 0.5]);

    // the whole width, for both: the frame after the last one is the first
    expect(xs(generate([0, 0], true))).toEqual([-0.5, 0.5, -0.5, 0.5]);
    expect(xs(generate([1, 0], true))).toEqual([-0.5, 0.5, -0.5, 0.5]);

    // the pixels that are exposed are still the ones of the frame itself
    const { data } = generate([1, 0], true).imageData;

    expect([data[3], data[3 * 4 + 3]]).toEqual([0, 255]);
  });

  it("is empty for an empty image", () => {
    for (const algorithm of ["convex-hull", "stacked-quads"] as const) {
      const polygon = new PolygonGenerator(
        createImage(["....", "...."]),
        { algorithm },
        4
      );

      expect(polygon.positions).toHaveLength(0);
      expect(polygon.index).toHaveLength(0);
    }
  });

  it("reads the pixels of an image once for the same slice", () => {
    const image = createImage(tree, "cached.png");
    const generate = (settings = {}, vertices = 4) =>
      new PolygonGenerator(image, { threshold: 0.5, ...settings }, vertices);

    draws = 0;
    const first = generate();

    expect(draws).toBe(1);

    // other vertices, thresholds and algorithms use the same pixels
    expect(generate({}, 6).imageData).toBe(first.imageData);
    expect(generate({ threshold: 0.1 }).imageData).toBe(first.imageData);
    expect(generate({ algorithm: "stacked-quads" }).imageData).toBe(
      first.imageData
    );
    expect(draws).toBe(1);

    // another slice doesn't
    expect(generate({ slices: [2, 2], indices: [1, 1] }).imageData.width).toBe(
      4
    );
    expect(draws).toBe(2);
  });

  it("reads the pixels again when the image changes", () => {
    const image = createImage(tree, "before.png");

    draws = 0;
    new PolygonGenerator(image, {}, 4);

    Object.assign(image, {
      src: "after.png",
      pixels: imageFromRows(["##", "##"]),
    });

    expect(new PolygonGenerator(image, {}, 4).imageData.width).toBe(2);
    expect(draws).toBe(2);
  });
});
