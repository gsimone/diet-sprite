# The `.json` file format

`diet-sprite bake` writes one `.json` file per image, with the buffers of the geometry of every frame. This is the default format. For a smaller file that stores only stacked quads, see the [`.strips` format](strips-format.md).

```bash
diet-sprite bake app/assets/cloud.png --out baked/
```

`baked/cloud.json`:

```json
{
  "image":"cloud.png",
  "width":256,
  "height":256,
  "slices":[1,1],
  "accumulated":false,
  "coversNextFrame":false,
  "padding":0,
  "algorithm":"convex-hull",
  "frames":[
    {"index":[0,0],"areaReduction":0.2381716881534588,"positions":[-0.4921875,0.22526042,0,-0.4921875,-0.15904018,0,-0.34301758,-0.5,0,0.18515626,-0.5,0,0.43056065,-0.19324449,0,0.47619677,0.18705647,0,0.32289526,0.37539834,0,-0.10832436,0.4811692,0],"uv":[0.0078125,0.72526044,0.0078125,0.34095982,0.15698242,0,0.6851562,0,0.93056065,0.3067555,0.97619677,0.6870565,0.8228953,0.87539834,0.39167565,0.9811692],"indices":[0,1,2,0,2,3,0,3,4,0,4,5,0,5,6,0,6,7]}
  ]
}
```

## The file

| Field | Type | |
| --- | --- | --- |
| `image` | string | The file name of the image, without its folder. |
| `width`, `height` | number | The size of the whole image, in pixels. |
| `slices` | `[columns, rows]` | The cells of the flipbook. `[1, 1]` for a single sprite. A frame is `width / columns` by `height / rows` pixels. |
| `accumulated` | boolean | `true` when baked with `--accumulate`: `frames` then has a single geometry that covers every frame. |
| `coversNextFrame` | boolean | `true` when baked with `--cover-next-frame`: the geometry of a frame covers the next frame too. Always `false` for a single sprite. |
| `padding` | number | The `--padding` it was baked with, in pixels. |
| `algorithm` | string | `"convex-hull"` or `"stacked-quads"`. |
| `quadShape` | string | Only with `--quad-shape trapezoid`, and then `"trapezoid"`. Without it the quads are rectangles. |
| `gridRows` | `[top, bottom]` | Only with `--split grid`. The rows of a frame that the quads share equally between them, in pixels from the top, `bottom` not included. |
| `cuts` | number[] | Only with `--split shared`. The row of a frame where each quad starts, then the row where the last one ends, in pixels from the top: one more number than there are quads. The same for every frame. |
| `frames` | array | One geometry per frame, left to right then top to bottom. A single one with `--accumulate`. |

The fields are always in this order, and a field that does not apply is left out. A reader should skip the fields it does not know: more can be added.

With `--split shared`, for 4 quads on `impostor.png`:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --algorithm quads --quads 4 --split shared --out baked/
```

`baked/impostor.json` starts with:

```json
{
  "image":"impostor.png",
  "width":2048,
  "height":2048,
  "slices":[16,16],
  "accumulated":false,
  "coversNextFrame":false,
  "padding":0,
  "algorithm":"stacked-quads",
  "cuts":[21,36,49,95,108],
  "frames":[
```

Every frame then has 4 quads: rows 21 to 35, 36 to 48, 49 to 94 and 95 to 107.

## A frame

| Field | Type | |
| --- | --- | --- |
| `index` | `[column, row]` | The cell of the frame in the flipbook, from the top left. `[0, 0]` with `--accumulate`. |
| `areaReduction` | number | The share of the frame that the geometry does not cover. 0.25 means a quarter fewer pixels than a full quad. Negative when the geometry is larger than the frame, which happens with triangles. 1 for a frame without solid pixels. |
| `positions` | number[] | `x, y, z` for every vertex. `x` and `y` go from -0.5 to 0.5 over the frame, `y` pointing up. `z` is 0. |
| `uv` | number[] | `u, v` for every vertex, in the whole image, `v` pointing up. The top left of the image is `0, 1`. |
| `indices` | number[] | Three vertices for every triangle, counter clockwise. |

- Positions do not depend on the size of the image: a frame is always 1 by 1. Scale the mesh for frames that are not square.
- The uvs of a frame point to its own cell. For a vertex at `x, y` in the cell `column, row`: `u = (column + x + 0.5) / columns` and `v = 1 - (row + 0.5 - y) / rows`.
- A convex polygon is a triangle fan around its first vertex.
- A stacked quad has 4 vertices in the order top left, top right, bottom left, bottom right, and the indices `i, i+2, i+3, i, i+3, i+1`. Quads go from top to bottom.
- With `"quadShape":"trapezoid"`, the two left vertices of a quad do not have the same `x`, and neither do the two right ones. The top and bottom sides are still horizontal. Nothing else changes.
- With `--split grid` and `--split shared`, every frame has the same number of quads, on the same rows: vertex `n` of a frame is the same corner of the same quad in every frame, and only its `x` and `u` change. A quad without solid pixels is still there, without width, at the left of the frame.
- With the other splits, a quad without solid pixels is left out, and a frame can have fewer quads than `--quads`.
- A frame without solid pixels has empty `positions`, `uv` and `indices`. With `--split grid` and `--split shared` it has the usual number of quads instead, all without width.
- Positions and uvs are 32-bit floats, written with as few digits as they need. `-0` can appear, and is a valid JSON number.
- With `--vertices 3`, or with `--no-stay-inside`, positions can go out of -0.5 to 0.5 and uvs out of the cell.

To draw a file, see [using baked files in three.js](baked-files-in-three.md).
