# diet-sprite

## Unreleased

The geometries are now made by a WebAssembly module, built from the Rust crate that is also the new `diet-sprite` command line tool. The module comes inside the package: there is no file to serve and nothing to await. See the [migration notes](https://github.com/gsimone/diet-sprite/blob/main/docs/migration.md).

**Breaking**

- The `filter` setting is the name of a filter, `"alpha"`, `"luminance"` or `"value"`, and no longer a function. `checkPointAlpha`, `checkPointLuminance` and `checkPointValue` are still exported and are now those names, so passing them keeps working. Filters of your own are no longer possible.
- The `getPoints`, `findSmallestEnclosingCircle` and `createCircumscribedTriangle` methods of the `PolygonGenerator` are gone, and so are its `points` and `debug` properties.
- The triangles of a convex polygon are listed in another order, as a fan around its first vertex.
- `earcut` is no longer a dependency.

**Changed**

- Settings are given as an object: `new DietSpriteGeometry(image, { vertices: 6, padding: 1 })`. Every setting is optional. The positional form, `new DietSpriteGeometry(image, vertices, threshold, slices, indices, accumulateSprites, …)`, still works and is deprecated.
- `accumulateSprites` is `false` by default in the options of `DietSpriteGeometry`, as it is in the `PolygonGenerator`: with `slices`, the geometry is the one of the cell in `indices`. The deprecated positional form keeps the default it always had, `true`.
- The `PolygonGenerator` takes `vertices` with its other settings, 8 by default. Its third argument still works and overrides it. Its settings are optional, and it takes a texture as well as an image.
- An image or a texture that has not loaded yet throws an error that says so, and tells to make the geometry once it has loaded.
- `geometry.userData.areaReduction` is the name of the share of the quad that is not drawn. `userData.reduction` still holds the same number.
- The `three` peer dependency is `>=0.139.0`. It was `^0.139.2`, which only allowed 0.139.x.
- Convex polygons now cover every solid pixel entirely, where the pixels on the right and bottom edges of a sprite could be left out.
- Convex polygons never leave the image or their cell of a flipbook, where they could show the neighbouring cells. Polygons with 4 or 5 vertices can be larger than before because of it, and the new `stayInside` setting turns it off. Triangles still leave the image.
- After the hull is simplified, a search picks the smallest polygon whose sides lie on sides of the hull. Polygons of few vertices are smaller for it.
- With 3 vertices, the geometry is the smallest triangle that is found around the sprite, and no longer the triangle with equal sides around its smallest circle. It draws much less. A number of vertices under 3 is taken as 3.
- Geometries are generated an order of magnitude faster: the image is scanned from the edges of each row instead of pixel by pixel, the hull simplification no longer re-evaluates every edge on every iteration, and the pixels read from an image are reused between calls.

**Added**

- `StackedQuadsGeometry` and the `stacked-quads` algorithm, which cover a sprite with quads stacked on top of each other, for tall and concave sprites: `new StackedQuadsGeometry(image, { quads: 6 })`. It takes the same options object, and a number in its place is the number of quads.
- The `quadSplit` setting, which tells where the quads are cut: `"optimal"` for the smallest area, `"uniform"` for the same height, and `"grid"` or `"shared"` for quads on the same rows in every frame of a flipbook.
- `quadSplit: "grid"` gives the quads the same height. The `gridRows` setting tells over which rows: `"content"`, the default, for the rows that at least one frame uses, `"frame"` for the whole height, or the rows themselves.
- `quadSplit: "shared"` cuts every frame on the rows where the quads of all the frames together are the smallest. The library finds these rows itself, and remembers them for the image and the settings.
- `getSolidRows` and `getSharedCuts`, which return the rows that `grid` and `shared` use, for code that needs them.
- The `quadShape` setting. With `"trapezoid"`, the left and right sides of the quads lean to follow the sprite: the same 4 vertices per quad, fewer pixels drawn.
- The `filter` and `alphaColor` settings can be given to `DietSpriteGeometry` and `StackedQuadsGeometry`, and no longer only to the `PolygonGenerator`.
- The image can be an `HTMLCanvasElement`, an `ImageBitmap` or an `OffscreenCanvas`, as well as an `HTMLImageElement`, or a texture that holds any of them.
- The `coverNextFrame` setting, which makes the geometry of a frame of a flipbook cover the next frame too, for flipbooks that blend between frames.
- The `padding` setting, which leaves pixels around the sprite for what texture filtering and mipmaps add around it.
- The `Options`, `DietSpriteOptions`, `StackedQuadsOptions` and `SpriteImage` types.
- A command line tool, in `rust/`, that bakes folders of images offline to `.json` or `.strips` files, with options per image, previews and a check for CI. See the [command line reference](https://github.com/gsimone/diet-sprite/blob/main/docs/cli.md).
