# diet-sprite

Tight geometry around the solid pixels of sprites and flipbooks, for three.js, so the GPU draws fewer transparent pixels.

A sprite is usually drawn on a quad, and a large part of that quad is transparent. `diet-sprite` reads the image and makes a `BufferGeometry` that covers only the solid pixels.

```bash
npm install --allow-remote=all https://pkg.pr.new/gsimone/diet-sprite/diet-sprite@main three
```

`three` is a peer dependency, 0.139 or later.

## A sprite

```js
import { DietSpriteGeometry } from "diet-sprite";
import { Mesh, MeshBasicMaterial, TextureLoader } from "three";

// the geometry is made from the pixels of the image, so the texture has to be loaded first
const texture = await new TextureLoader().loadAsync("cloud.png");

const geometry = new DietSpriteGeometry(texture); // a convex polygon of up to 8 vertices
const material = new MeshBasicMaterial({ map: texture, transparent: true });
const sprite = new Mesh(geometry, material);

console.log(geometry.userData.areaReduction); // the share of the quad that is no longer drawn
```

- The geometry replaces a `PlaneGeometry(1, 1)`. It has `position`, `uv` and `normal` attributes, so any material with a `map` works.
- With the defaults, the pixels with an alpha of 1 or 2 out of 255 are not solid, and the geometry can leave them out. For a geometry that cuts nothing, use `{ threshold: 0 }`, with `padding: 1` if the texture is filtered.
- **Make the geometry after the texture has loaded.** The constructor reads the pixels immediately, and throws on an image or a texture that is still loading. `new TextureLoader().load(url)` returns such a texture: use `loadAsync`, or make the geometry in the `onLoad` callback of `load`.
- The image can be an `<img>`, a canvas, an `ImageBitmap`, or a texture that holds one. It has to be readable by a canvas.
- Nothing has to be awaited for the library itself. The geometry is made by a WebAssembly module that is inside the bundle.
- It needs a `document`, so it does not run in a Web Worker or in Node. To make geometry in a build step, use the [command line tool](https://github.com/gsimone/diet-sprite/blob/main/docs/cli.md).

Settings are given as an object, and each of them is optional:

```js
// 6 vertices at most, with 1 pixel left around the sprite
const padded = new DietSpriteGeometry(texture, { vertices: 6, padding: 1 });
```

## A tree, or another concave sprite

A convex polygon cannot follow a sprite with a narrow part, like a tree with a thin trunk and a wide crown. `StackedQuadsGeometry` covers it with quads stacked top to bottom, each as wide as the sprite is there.

```js
import { StackedQuadsGeometry } from "diet-sprite";

const geometry = new StackedQuadsGeometry(texture, { quads: 6 }); // up to 6 quads
```

The quads are rectangles. With `quadShape: "trapezoid"`, their left and right sides lean to follow the sprite, for the same 4 vertices per quad and fewer pixels drawn.

```js
const leaning = new StackedQuadsGeometry(texture, { quads: 6, quadShape: "trapezoid" });
```

| Convex polygon | Stacked quads | Stacked trapezoids |
| --- | --- | --- |
| ![A convex polygon of 8 vertices around a sprite](https://raw.githubusercontent.com/gsimone/diet-sprite/main/docs/images/shape-polygon.png) | ![4 stacked rectangles around the same sprite](https://raw.githubusercontent.com/gsimone/diet-sprite/main/docs/images/shape-rectangles.png) | ![4 stacked trapezoids around the same sprite](https://raw.githubusercontent.com/gsimone/diet-sprite/main/docs/images/shape-trapezoids.png) |
| `new DietSpriteGeometry(texture, { vertices: 8 })` | `new StackedQuadsGeometry(texture, { quads: 4 })` | the same, with `quadShape: "trapezoid"` |

## A flipbook

A flipbook is an image cut into a grid of cells, and each cell holds one frame.

```js
// a flipbook of 16 columns and 16 rows: the geometry of the frame in column 3, row 2
const one = new DietSpriteGeometry(texture, { slices: [16, 16], indices: [3, 2] });

// one geometry that covers every frame
const all = new DietSpriteGeometry(texture, { slices: [16, 16], accumulateSprites: true });
```

For a flipbook played by moving the vertices of one mesh, every frame can get its quads on the same rows, with `quadSplit: "shared"`:

```js
const shared = new StackedQuadsGeometry(texture, {
  quads: 6,
  slices: [16, 16],
  indices: [3, 2],
  quadSplit: "shared",
});
```

The library finds the rows itself, and remembers them for the other frames. See [the same quads for every frame](https://github.com/gsimone/diet-sprite/blob/main/docs/api.md#the-same-quads-for-every-frame).

## Settings

```js
new DietSpriteGeometry(imageOrTexture, options);
new StackedQuadsGeometry(imageOrTexture, options);
```

`options` is an object with any of these, or nothing. For `StackedQuadsGeometry`, a number in its place is the number of quads.

| Setting | Default | For | What it does |
| --- | --- | --- | --- |
| `vertices` | `8` | polygon | The largest number of vertices of the polygon. 4 to 8 is usually enough. Under 3 is taken as 3: a triangle, which is not kept inside the image. |
| `stayInside` | `true` | polygon | Keep the polygon inside the image, or inside its cell, so that it cannot show the cells next to it. |
| `quads` | `8` | quads | The largest number of quads. |
| `quadShape` | `"rectangle"` | quads | `"rectangle"` for quads with vertical sides, `"trapezoid"` for sides that lean to follow the sprite. |
| `quadSplit` | `"optimal"` | quads | Where the quads are cut: `"optimal"` for the smallest area, `"uniform"` for quads of the same height. For the same rows in every frame of a flipbook: `"grid"` for quads of the same height, `"shared"` for rows picked for all the frames together. |
| `gridRows` | `"content"` | quads | The rows that the quads of the `"grid"` split are on: `"content"` for the rows that at least one frame uses, `"frame"` for the whole height, or the rows themselves. |
| `threshold` | `0.01` | both | A pixel is solid when what the `filter` measures in it, from 0 to 1, is over this. The default leaves out the pixels with an alpha of 1 or 2 out of 255. With 0, every pixel that is not fully transparent is solid. |
| `filter` | `"alpha"` | both | What is measured in a pixel: `"alpha"`, or `"luminance"` or `"value"` for sprites on a black background. |
| `alphaColor` | none | both | A color that is never solid, as `[red, green, blue]` from 0 to 255, for sprites on a background of one color. |
| `padding` | `0` | both | The pixels left around the solid pixels. Use 1 or more when the edges of the sprite look cut by texture filtering or mipmaps. It does not bring back the pixels under the `threshold`. |
| `slices` | `[1, 1]` | both | The cells of a flipbook, as `[columns, rows]`. |
| `indices` | `[0, 0]` | both | The cell to make the geometry for, as `[column, row]` from the top left. |
| `accumulateSprites` | `false` | both | Make one geometry that covers every frame of the flipbook. |
| `coverNextFrame` | `false` | both | Make the geometry of a frame cover the next frame too, for flipbooks that blend between frames. |

`new DietSpriteGeometry(imageOrTexture, vertices, threshold, slices, indices, accumulateSprites, stayInside, coverNextFrame, padding)` still works and is deprecated. In this form `accumulateSprites` is `true` unless it is given, as it always was.

## Documentation

- [API reference](https://github.com/gsimone/diet-sprite/blob/main/docs/api.md): every class and setting.
- [Choosing a shape](https://github.com/gsimone/diet-sprite#choosing-a-shape): polygon, quads or trapezoids, and the flipbook options.
- [Measurements](https://github.com/gsimone/diet-sprite/blob/main/docs/measurements.md): what each shape draws on the sample images.
- [Command line](https://github.com/gsimone/diet-sprite/blob/main/docs/cli.md): bake folders of images offline, to `.json` or `.strips` files.
- [Using baked files in three.js](https://github.com/gsimone/diet-sprite/blob/main/docs/baked-files-in-three.md).
- [Migrating from 0.0.1](https://github.com/gsimone/diet-sprite/blob/main/docs/migration.md), the version before this one.
- [Test tool](https://gsim.one/diet-sprite/): try your own images.

## License

MIT
