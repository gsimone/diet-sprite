/** What a variant is, when to use it and what it costs. The numbers are the ones of the docs. */
export type Explainer = {
  title: string;
  /** What it is, in a sentence */
  what: string;
  /** When and where to use it */
  when?: string;
  /** What it costs, or when not to use it */
  cost?: string;
};

export const EXPLAINERS: Record<string, Explainer> = {
  "shape.polygon": {
    title: "Polygon",
    what: "A convex polygon around the sprite, with as many vertices as you pick.",
    when: "Single sprites and particles. It saves the most for its vertices: 4 to 8 are usually enough.",
    cost: "It can't follow a dent. An L or a crescent keeps its empty corner, which stacked quads cut out.",
  },
  "shape.quads": {
    title: "Stacked quads",
    what: "Rectangles stacked from top to bottom, each as wide as the sprite is on its rows.",
    when: "Tall or uneven shapes that a convex polygon wraps loosely, and shaders that need vertical sides.",
    cost: "4 vertices for each quad: 6 quads are 24 vertices, where a polygon has 8.",
  },
  "shape.trapezoids": {
    title: "Trapezoids",
    what: "The same stacked quads, with left and right sides that lean to follow the sprite.",
    when: "Whenever you use stacked quads and nothing needs vertical sides. Same vertices, and fewer pixels on every image that was measured.",
    cost: "In a .strips file, 4 numbers for each quad in place of 2.",
  },
  vertices: {
    title: "Vertices",
    what: "The corners of the polygon. More of them fit the sprite closer.",
    when: "Start at 8 and go down. Past 8 the gain is small.",
    cost: "With 3 it is a triangle, which can leave the image even with stay inside on.",
  },
  "stayInside.true": {
    title: "Stay inside: on",
    what: "The polygon stays in the image, or in its cell of a flipbook.",
    when: "Always, unless you know what is around the sprite. It is the default.",
  },
  "stayInside.false": {
    title: "Stay inside: off",
    what: "The polygon is free to leave the image, which often makes it smaller with 4 or 5 vertices.",
    when: "Single sprites with nothing but transparency around them.",
    cost: "In a flipbook, the part that leaves the cell shows the neighbouring frames.",
  },
  quads: {
    title: "Quads",
    what: "How many quads are stacked. More of them follow the shape closer.",
    when: "4 to 8 for most sprites.",
    cost: "4 vertices each. With optimal cuts, fewer are returned when the sprite doesn't need them all.",
  },
  "cuts.optimal": {
    title: "Optimal cuts",
    what: "Each frame is cut where its own area is the smallest.",
    when: "You want the fewest pixels drawn and swap the geometry with the frame. It is the default.",
    cost: "Every frame has its own rows, so the vertices can't be moved by a shader.",
  },
  "cuts.uniform": {
    title: "Uniform cuts",
    what: "Quads of the same height, over the height of the sprite.",
    when: "You want regular quads, for example to index them by height.",
    cost: "It usually draws more pixels than optimal cuts.",
  },
  "cuts.grid": {
    title: "Grid cuts",
    what: "Quads of the same height, on the same rows in every frame. Only their left and right sides change.",
    when: "A flipbook played by one mesh, with a vertex shader that moves the sides. It is what a .strips file stores by default.",
    cost: "About 3% less of the area saved than cutting each frame on its own.",
  },
  "cuts.shared": {
    title: "Shared cuts",
    what: "The same rows in every frame too, but picked where all the frames together have the smallest area.",
    when: "The same as grid cuts, when a longer bake is fine. It drew less than grid on every flipbook that was measured.",
    cost: "A slower bake.",
  },
  "filter.alpha": {
    title: "Solid by alpha",
    what: "A pixel is solid when its alpha is over the threshold.",
    when: "Images with transparency. It is the default.",
  },
  "filter.luminance": {
    title: "Solid by luminance",
    what: "A pixel is solid when it is bright enough, as the eye sees brightness.",
    when: "Images without alpha on a black background, drawn with additive blending: fire, sparks, glows.",
  },
  "filter.value": {
    title: "Solid by value",
    what: "A pixel is solid when the average of its red, green and blue is over the threshold.",
    when: "The same images as luminance, when red and blue must count as much as green.",
  },
  threshold: {
    title: "Threshold",
    what: "How solid a pixel has to be to count, in hundredths.",
    when: "Low for soft sprites like smoke, so that their faint edges are kept. 0 keeps every pixel that is not fully transparent.",
    cost: "The lower it is, the larger the geometry. Too high cuts into the sprite.",
  },
  padding: {
    title: "Padding",
    what: "Pixels left around the sprite.",
    when: "The edges look cut: texture filtering and mipmaps add a soft border that a tight geometry clips. 1 is enough for a sprite drawn at its own size.",
    cost: "A slightly larger geometry.",
  },
  gridSize: {
    title: "Grid size",
    what: "The frames on a side of the flipbook: 16 is 16 by 16 frames. 1 is a single sprite.",
  },
  "covers.frame": {
    title: "Covers its frame",
    what: "One geometry for each frame, as tight as it can be.",
    when: "Flipbooks that jump from a frame to the next. The geometry is swapped with the frame.",
  },
  "covers.next": {
    title: "Covers the next frame",
    what: "The geometry of each frame also covers the frame after it.",
    when: "Flipbooks that fade from a frame to the next. A geometry that only fits its own frame cuts into the next one during the blend.",
    cost: "A little more drawn: 79.9% of the area saved on the dragon, against 82.4%. A .strips file doesn't need it, its shader merges the frames.",
  },
  "covers.all": {
    title: "One for all frames",
    what: "A single geometry that covers every frame of the flipbook.",
    when: "One mesh that never changes: instanced particles that are each on their own frame.",
    cost: "It saves the least, only what is empty in every frame: 63% on the dragon, against 82.4%.",
  },
  impostor: {
    title: "Octahedral impostor",
    what: "A flipbook of views of an object from all around, on a quad that faces the camera. The three views nearest to the camera are blended.",
    when: "Far objects drawn as one quad in place of their mesh: trees, props, crowds. The vertex shader merges the quads of the three views.",
    cost: "Three merged views draw 1.67 pixels for each solid one, against 1.28 for a single view. The full quad draws 7.57.",
  },
  "impostor.shape.rectangles": {
    title: "Quads",
    what: "Rectangles: 2 numbers for each quad of each view.",
    when: "The table has to be small, or the shader needs vertical sides.",
    cost: "1.39 pixels drawn for each solid one, against 1.28 with trapezoids.",
  },
  "impostor.shape.trapezoids": {
    title: "Trapezoids",
    what: "Sides that lean: 4 numbers for each quad of each view.",
    when: "Drawing fewer pixels matters more than the size of the table.",
    cost: "Twice the bytes. When views are merged, a side that leans far can stick out.",
  },
  "impostor.bits.4": {
    title: "4 bits",
    what: "Half a byte for each number: a view of 8 quads is 8 bytes.",
    when: "The table has to be as small as it can be, for example to fit in two integers per view.",
    cost: "Sides are rounded outwards to a fifteenth of the width of the frame. With rectangles, 1.66 pixels are drawn for each solid one, against 1.39 with 8 bits.",
  },
  "impostor.bits.8": {
    title: "8 bits",
    what: "A byte for each number. The bytes of the file are a texture as they are.",
    when: "Almost always. It is the default, and within 0.02 of the exact sides.",
  },
  "impostor.bits.16": {
    title: "16 bits",
    what: "Two bytes for each number: the sides are exact.",
    when: "Frames much larger than 256 pixels, where a byte is coarser than a pixel.",
    cost: "Twice the bytes, for almost nothing at this size.",
  },
  "impostor.blend.true": {
    title: "3 views blended",
    what: "The three views around the camera, mixed by how near each one is.",
    when: "The object turns smoothly as the camera moves.",
    cost: "The quads cover all three views, and the blend shows as a ghost where the views differ.",
  },
  "impostor.blend.false": {
    title: "Nearest view",
    what: "Only the view nearest to the camera.",
    when: "Tiny or far objects, where a pop from a view to the next isn't seen.",
    cost: "The object jumps from view to view as the camera moves.",
  },
};

/** The explainer of a key, if it has one. */
export function explainerOf(key: string | null | undefined): Explainer | null {
  return (key && EXPLAINERS[key]) || null;
}
