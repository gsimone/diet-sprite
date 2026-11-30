import { Filter } from "./filters";
import { wasmBase64 } from "./wasmModule";

/**
 * The geometry generation itself, compiled from the Rust crate in `rust/`. The same code makes the
 * geometries of the command line tool.
 *
 * A sprite is made in steps so that it can be made of more than one frame: it is started with its
 * size, the pixels of each frame are added to it, and the geometry is made around all of them.
 */
type Module = {
  memory: WebAssembly.Memory;
  begin(width: number, height: number): void;
  input(length: number): number;
  add_pixels(filter: number, threshold: number, transparentColor: number): void;
  keep(): void;
  shared_cuts(
    count: number,
    quadShape: number,
    padding: number,
    coverNext: number
  ): number;
  cuts(length: number): number;
  solid_rows_start(padding: number): number;
  solid_rows_end(): number;
  bake(
    algorithm: number,
    count: number,
    split: number,
    quadShape: number,
    gridTop: number,
    gridBottom: number,
    stayInside: number,
    padding: number,
    frameWidth: number,
    frameHeight: number,
    columns: number,
    rows: number,
    column: number,
    row: number
  ): number;
  positions(): number;
  uvs(): number;
  indices(): number;
  index_count(): number;
  area_reduction(): number;
};

let module: Module | undefined;

/**
 * The module is compiled the first time it is needed, on the spot: it is small enough for
 * nothing to have to be awaited before a geometry can be made.
 */
function getModule(): Module {
  if (!module) {
    const binary = atob(wasmBase64);
    const bytes = new Uint8Array(binary.length);

    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);

    module = new WebAssembly.Instance(new WebAssembly.Module(bytes), {})
      .exports as unknown as Module;
  }

  return module;
}

const FILTERS: Record<Filter, number> = { alpha: 0, luminance: 1, value: 2 };
const SPLITS = { optimal: 0, uniform: 1, grid: 2 };
// a quad between each of the rows that were written and the next
const SPLIT_ON_CUTS = 3;
const SHAPES = { rectangle: 0, trapezoid: 1 };

// counts are whole numbers that can't be negative on the other side
const count = (value: number) => Math.max(0, Math.floor(value)) || 0;

// a row is a whole number, that is put back in the image on the other side when it is out of it
const row = (value: number) =>
  Math.max(-0x80000000, Math.min(0x7fffffff, Math.floor(value))) || 0;

/**
 * Starts a sprite of a size in pixels, with nothing in it.
 */
export function beginSprite(width: number, height: number) {
  getModule().begin(width, height);
}

/**
 * Adds what is solid in the pixels of a frame to the sprite. The frame has the size of the sprite.
 *
 * @param alphaColor A color that is never solid, for images that use one instead of transparency
 */
export function addPixels(
  { data }: ImageData,
  filter: Filter,
  threshold: number,
  alphaColor?: [number, number, number]
) {
  const { memory, input, add_pixels } = getModule();

  // the memory can move when room is made in it: it is looked up after that
  const pointer = input(data.length);
  new Uint8Array(memory.buffer, pointer, data.length).set(data);

  const [r, g, b] = (alphaColor ?? []).map((channel) => channel & 255);

  add_pixels(
    FILTERS[filter] ?? FILTERS.alpha,
    threshold,
    alphaColor ? (r << 16) | (g << 8) | b : -1
  );
}

/**
 * The rows [top, bottom) of the sprite that have solid pixels, with the padding of its geometry,
 * if there are any.
 */
export function getSpriteRows(padding: number): [number, number] | undefined {
  const { solid_rows_start, solid_rows_end } = getModule();
  const top = solid_rows_start(count(padding));

  return top < 0 ? undefined : [top, solid_rows_end()];
}

/**
 * Sets the sprite aside as a frame of a flipbook, and starts another one with nothing in it.
 */
export function keepSprite() {
  getModule().keep();
}

/**
 * The rows where to cut every sprite that was set aside in a number of quads, for the quads of
 * all of them to be the smallest: one more row than there are quads, from the first to the last.
 *
 * @param coverNext Each sprite is cut as if it covered the one that was set aside after it too
 */
export function getSharedSpriteCuts(
  quads: number,
  quadShape: keyof typeof SHAPES,
  padding: number,
  coverNext: boolean
): number[] {
  const { memory, shared_cuts } = getModule();
  const rows = Math.max(1, count(quads)) + 1;

  const pointer = shared_cuts(
    count(quads),
    SHAPES[quadShape] ?? SHAPES.rectangle,
    count(padding),
    coverNext ? 1 : 0
  );

  return Array.from(new Int32Array(memory.buffer, pointer, rows));
}

export type BakeOptions = {
  algorithm: "convex-hull" | "stacked-quads";
  /** The vertices of the convex polygon, or the number of stacked quads */
  count: number;
  quadSplit: keyof typeof SPLITS;
  quadShape: keyof typeof SHAPES;
  /**
   * The rows of the grid split: the two that the quads share equally, or the row where each of
   * them starts and the one where the last ends.
   */
  gridRows?: number[];
  stayInside: boolean;
  padding: number;
  /** The size that positions are a fraction of: the size of a frame of the flipbook */
  frame: [number, number];
  slices: [number, number];
  indices: [number, number];
};

/**
 * Makes the geometry around the sprite: its positions, uvs and triangles, and the share of the
 * frame that it doesn't cover.
 */
export function bakeSprite(options: BakeOptions) {
  const wasm = getModule();
  const gridRows = options.gridRows ?? [];
  const [top, bottom] = gridRows.length === 2 ? gridRows : [-1, -1];
  let split = SPLITS[options.quadSplit] ?? SPLITS.optimal;

  if (split === SPLITS.grid && gridRows.length > 2) {
    // the memory can move when room is made in it: it is looked up after that
    const pointer = wasm.cuts(gridRows.length);

    new Int32Array(wasm.memory.buffer, pointer, gridRows.length).set(
      gridRows.map(row)
    );
    split = SPLIT_ON_CUTS;
  }

  const vertices = wasm.bake(
    options.algorithm === "stacked-quads" ? 1 : 0,
    count(options.count),
    split,
    SHAPES[options.quadShape] ?? SHAPES.rectangle,
    row(top),
    row(bottom),
    options.stayInside ? 1 : 0,
    count(options.padding),
    options.frame[0],
    options.frame[1],
    count(options.slices[0]),
    count(options.slices[1]),
    count(options.indices[0]),
    count(options.indices[1])
  );

  // copies: what is in the memory of the module is only good until the next geometry
  const { buffer } = wasm.memory;

  return {
    positions: new Float32Array(buffer, wasm.positions(), vertices * 3).slice(),
    uv: new Float32Array(buffer, wasm.uvs(), vertices * 2).slice(),
    index: new Uint32Array(buffer, wasm.indices(), wasm.index_count()).slice(),
    areaReduction: wasm.area_reduction(),
  };
}
