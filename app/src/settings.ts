import { PolygonGenerator, getSharedCuts, getSolidRows } from "diet-sprite";

/** The shape of the geometry: a convex polygon, or quads stacked from top to bottom. */
export type Shape = "polygon" | "quads" | "trapezoids";

/** Where the stacked quads are cut. `grid` and `shared` give every frame the same rows. */
export type Cuts = "optimal" | "uniform" | "grid" | "shared";

/** What a geometry covers: its frame, its frame and the next one, or all the frames at once. */
export type Covers = "frame" | "next" | "all";

export type Filter = "alpha" | "luminance" | "value";

/** Everything the demo lets you change. One of these describes a variant completely. */
export type DemoSettings = {
  shape: Shape;
  vertices: number;
  stayInside: boolean;
  quads: number;
  cuts: Cuts;
  threshold: number;
  padding: number;
  filter: Filter;
  /** The number of frames of the image, a square number: 256 is a flipbook of 16x16 */
  gridSize: number;
  covers: Covers;
};

export const DEFAULT_SETTINGS: DemoSettings = {
  shape: "polygon",
  vertices: 5,
  stayInside: true,
  quads: 6,
  cuts: "optimal",
  threshold: 0,
  padding: 0,
  filter: "alpha",
  gridSize: 1,
  covers: "frame",
};

export const SHAPES: { value: Shape; label: string }[] = [
  { value: "polygon", label: "Polygon" },
  { value: "quads", label: "Quads" },
  { value: "trapezoids", label: "Trapezoids" },
];

export const CUTS: { value: Cuts; label: string }[] = [
  { value: "optimal", label: "Optimal" },
  { value: "uniform", label: "Uniform" },
  { value: "grid", label: "Grid" },
  { value: "shared", label: "Shared" },
];

export const COVERS: { value: Covers; label: string }[] = [
  { value: "frame", label: "Frame" },
  { value: "next", label: "+ next" },
  { value: "all", label: "All frames" },
];

export const FILTERS: { value: Filter; label: string }[] = [
  { value: "alpha", label: "Alpha" },
  { value: "luminance", label: "Luminance" },
  { value: "value", label: "Value" },
];

export function slicesOf(settings: DemoSettings): [number, number] {
  const side = Math.max(1, Math.round(Math.sqrt(settings.gridSize)));
  return [side, side];
}

/** A flipbook that gets a geometry per frame: the only case where frames can share their cuts. */
export function hasFrameGeometries(settings: DemoSettings) {
  return settings.gridSize > 1 && settings.covers !== "all";
}

/** The cuts that the settings can have: one sprite, or one geometry for all, has no rows to share. */
export function availableCuts(settings: DemoSettings) {
  return hasFrameGeometries(settings) ? CUTS : CUTS.slice(0, 2);
}

/**
 * The settings with what can't apply taken out, so that the canvas, the code and the command
 * all describe the same geometry.
 */
export function normalize(settings: DemoSettings): DemoSettings {
  const single = settings.gridSize <= 1;
  const cuts = availableCuts(settings).some(
    ({ value }) => value === settings.cuts
  )
    ? settings.cuts
    : "optimal";

  return { ...settings, cuts, covers: single ? "frame" : settings.covers };
}

/**
 * Makes the geometries of an image for the settings, a frame at a time.
 *
 * `count` is the number of different geometries: one, or one per frame.
 */
export function createBaker(image: HTMLImageElement, raw: DemoSettings) {
  const settings = normalize(raw);
  const slices = slicesOf(settings);
  const frames = slices[0] * slices[1];
  const all = settings.covers === "all";
  const isQuads = settings.shape !== "polygon";

  const cache = new Map<number, PolygonGenerator>();

  const bake = (frame: number) => {
    const key = all ? 0 : frame;
    let polygon = cache.get(key);

    if (!polygon) {
      polygon = new PolygonGenerator(image, {
        slices,
        indices: [key % slices[0], Math.floor(key / slices[0])],
        threshold: settings.threshold,
        filter: settings.filter,
        padding: settings.padding,
        accumulateSprites: all,
        coverNextFrame: settings.covers === "next",
        algorithm: isQuads ? "stacked-quads" : "convex-hull",
        vertices: settings.vertices,
        stayInside: settings.stayInside,
        quads: settings.quads,
        quadShape: settings.shape === "trapezoids" ? "trapezoid" : "rectangle",
        quadSplit: settings.cuts,
      });
      cache.set(key, polygon);
    }

    return polygon;
  };

  return { slices, frames, count: all ? 1 : frames, bake };
}

/** The command that bakes the same geometry offline. */
export function toCommand(raw: DemoSettings, file = "sprite.png") {
  const settings = normalize(raw);
  const [columns, rows] = slicesOf(settings);
  const parts = ["diet-sprite bake", file];

  if (settings.gridSize > 1) parts.push(`--slices ${columns}x${rows}`);

  if (settings.shape === "polygon") {
    if (settings.vertices !== 8) parts.push(`--vertices ${settings.vertices}`);
    if (!settings.stayInside) parts.push("--no-stay-inside");
  } else {
    parts.push("--algorithm quads");
    if (settings.quads !== 8) parts.push(`--quads ${settings.quads}`);
    if (settings.shape === "trapezoids") parts.push("--quad-shape trapezoid");
    if (settings.cuts !== "optimal") parts.push(`--split ${settings.cuts}`);
  }

  if (settings.filter !== "alpha") parts.push(`--filter ${settings.filter}`);
  if (settings.threshold !== 0.01)
    parts.push(`--threshold ${settings.threshold}`);
  if (settings.padding > 0) parts.push(`--padding ${settings.padding}`);
  if (settings.covers === "next") parts.push("--cover-next-frame");
  if (settings.covers === "all") parts.push("--accumulate");

  return parts.join(" ");
}

/** The call of the library that makes the same geometry in the browser. */
export function toLibraryCode(raw: DemoSettings) {
  const settings = normalize(raw);
  const [columns, rows] = slicesOf(settings);
  const isQuads = settings.shape !== "polygon";
  const isFlipbook = settings.gridSize > 1;
  const name = isQuads ? "StackedQuadsGeometry" : "DietSpriteGeometry";

  const options = [
    ...(isQuads
      ? [
          `quads: ${settings.quads}`,
          settings.shape === "trapezoids" ? `quadShape: "trapezoid"` : "",
          settings.cuts !== "optimal" ? `quadSplit: "${settings.cuts}"` : "",
        ]
      : [
          `vertices: ${settings.vertices}`,
          settings.stayInside ? "" : "stayInside: false",
        ]),
    `threshold: ${settings.threshold}`,
    settings.filter !== "alpha" ? `filter: "${settings.filter}"` : "",
    settings.padding > 0 ? `padding: ${settings.padding}` : "",
    isFlipbook ? `slices: [${columns}, ${rows}]` : "",
    isFlipbook && settings.covers !== "all" ? "indices: [column, row]" : "",
    settings.covers === "all" ? "accumulateSprites: true" : "",
    settings.covers === "next" ? "coverNextFrame: true" : "",
  ].filter(Boolean);

  return [
    `import { ${name} } from "diet-sprite";`,
    "",
    isFlipbook && settings.covers !== "all"
      ? "// one geometry for each frame of the flipbook"
      : "",
    `const geometry = new ${name}(texture, { ${options.join(", ")} });`,
  ]
    .filter((line, i) => line || i === 1)
    .join("\n");
}
