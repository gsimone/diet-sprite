# How it works

## One core, two faces

The geometry is made by a Rust crate, in `rust/`. It is used in two ways:

- compiled to a binary, it is the `diet-sprite` command line tool, which decodes `.png` files itself;
- compiled to WebAssembly, it is inside the bundle of the npm package. There, JavaScript reads the pixels of the image with a canvas, hands them to the module, and wraps the buffers it gets back in a three.js `BufferGeometry`.

Given the same pixels and the same settings, both make the same geometry. `diet-sprite bake app/assets/cloud.png` and `new DietSpriteGeometry(image)` give the same 8 vertices.

### Where the pixels can differ

The two do not read pixels the same way, so the command line reads them as a canvas would:

| | Library | Command line |
| --- | --- | --- |
| Alpha | As the canvas returns it. | As it is in the file. The same. |
| Colors, for `luminance`, `value` and a transparent color | As the canvas returns them: black for a fully transparent pixel, and multiplied by alpha, rounded, then divided back for a partly transparent one. | The same calculation, done on the colors of the file. |
| A flipbook with `accumulateSprites` / `--accumulate` | The frames are drawn on top of each other in a canvas, then the solid pixels are found. | The solid pixels of each frame are found, then merged. |

Two differences are left:

- **Partly transparent pixels, when colors are measured.** A browser can round a color one step of 255 away from what the command line calculates. This was checked against Chrome only. A pixel that is that close to the threshold can be solid on one side and not on the other. The `alpha` filter is not concerned.
- **One geometry for every frame, on sprites with soft edges.** Two faint pixels drawn on top of each other add up, and can pass a threshold that neither passes alone. The library can then find a few more solid pixels than the command line, and make a slightly larger geometry. Frame by frame, without accumulation, there is no such difference.

## From pixels to a geometry

1. **Find the solid pixels.** On every row, find the first and the last pixel that is solid: the one where the filter measures more than the threshold. Rows are walked from both ends towards the middle, so the inside of the sprite is never read.
2. **Add the padding.** Each row is widened by the padding, and reaches as far as the rows that are within the padding above and below it. The result never leaves the image, or the cell of a flipbook.
3. **Merge frames**, if asked. With `coverNextFrame`, a row goes from the leftmost to the rightmost solid pixel of the frame and of the one after it. With `--accumulate`, of every frame. The library accumulates earlier, by drawing the frames on top of each other before step 1.
4. **Make the shape**, from the first and last solid pixel of every row.

### Convex polygon

- Take the outer corners of the solid pixels of every row, and make their convex hull. Every solid pixel is then entirely inside the hull, not only its center.
- Reduce the number of vertices of the hull without uncovering anything:
  - go through the edges of the hull;
  - remove the edge whose removal adds the smallest triangle to the polygon, by extending its two neighbours until they meet;
  - repeat until the polygon has the number of vertices that was asked for.
- Removing edges one at a time goes wrong when few vertices are left: an early choice can rule out the best polygon. So a second step looks, among the polygons whose sides each lie on a side of the hull, for the smallest one with that many vertices. It is an exact search, over the 64 sides of the hull that the first step kept the longest. The smaller of the two polygons is returned. The most is gained with 4 and 5 vertices.
- The polygon never leaves the image, or its cell of a flipbook, so it cannot show the neighbouring cells: where two sides would meet outside, the border closes the polygon instead.
  - This can be turned off with `stayInside`. With 4 or 5 vertices the polygon is often smaller when it is free to go around the corners of the image, which is only safe when there is nothing but transparency around the sprite.
- With 3 vertices the polygon cannot stay inside: a triangle around a sprite that fills its image has to leave it. The triangle is looked for on its own, and is the smallest one that is found: with its sides on sides of the hull, or with a side that touches a vertex of the hull with its middle.

### Stacked quads

The rows of the sprite are cut in ranges, and each range becomes a quad.

Where the rows are cut:

- `optimal` picks the cuts that give the smallest total area for the sprite. It tries at most 256 evenly spaced rows as cuts. On a sprite with more rows than that, each cut is then moved to the best row near it.
- `uniform` cuts the height of the sprite in equal parts.
- `grid` cuts a fixed range of rows in equal parts, whatever the sprite. Every frame of a flipbook then has the same quads on the same rows. By default the range is the rows that at least one frame uses.
- `shared` also gives every frame the same rows, but picks them as `optimal` does, for the total area of all the frames. The library finds them the first time a geometry of the flipbook is made, and remembers them. On a single sprite there is nothing to share, and `shared` is `optimal`.

What a quad is:

- A **rectangle** is the smallest one around the solid pixels of its rows: as wide as the sprite is at its widest there.
- A **trapezoid** has the same top and bottom rows, and sides that lean. Each side is the straight line that leaves the least between itself and the solid pixels, without crossing any of them and without leaving the image. Its area only depends on where the side is halfway up, so the line is pushed as far in as the pixels allow there.

A quad covers its solid pixels entirely, whatever its shape.

## What comes out

Positions are fractions of the image, or of the cell, from -0.5 to 0.5. They are stored as 32-bit floats, and the uvs are calculated from the stored positions. The area saved is the area of the shape over the area of the image or the cell, subtracted from 1.

The exact layout is in the [API reference](api.md#what-a-geometry-contains) for the library, and in the [`.json`](json-format.md) and [`.strips`](strips-format.md) formats for the command line.

## What is guaranteed, and what is measured

- **Every solid pixel is under the geometry, entirely.** This holds for every shape and option. `rust/tests/properties.rs` checks it one pixel at a time on random sprites.
- **A polygon of 4 vertices or more, and every quad, stays inside its image or cell**, unless `stayInside` is off. The same tests check it.
- **How tight the geometry is** is not guaranteed. It is measured: see the [measurements](measurements.md).
