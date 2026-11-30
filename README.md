<h1 align="center">
  <img src="https://github.com/gsimone/diet-sprite/blob/main/_images_/logo.svg?raw=true&a=abc" />
</h1>
<p align="center">Tight geometry around the solid pixels of sprites and flipbooks, so the GPU draws fewer transparent pixels.</p>

<br />

A sprite is usually drawn on a quad, and a large part of that quad is transparent. `diet-sprite` reads the image and makes a geometry that covers only the solid pixels. There are two ways to use it:

- a **three.js library**, the [`diet-sprite` package](packages/diet-sprite), that makes the geometry in the browser from a loaded image;
- a **command line tool**, in [`rust/`](rust), that bakes folders of images to files in a build step.

Both run the same Rust code, so they make the same geometry from the same pixels. See [how it works](docs/how-it-works.md).

Working with a coding agent? Give it [this prompt](docs/agent-prompt.md): it picks the technique for each of your sprites and adds it to your project.

## In three.js

```bash
npm install --allow-remote=all https://pkg.pr.new/gsimone/diet-sprite/diet-sprite@main three
```

The package is built from this repository by [pkg.pr.new](https://pkg.pr.new/~/gsimone/diet-sprite) on every commit. `@main` is the last commit of the main branch: put a commit hash in its place to stay on one build. The `diet-sprite` on npm is an older version, with another API.

npm 12 and later refuse a package from a URL unless they are told to allow it: `--allow-remote=all` allows it for this command. Add `allow-remote=root` to the `.npmrc` of the project, so that later calls of `npm install` keep working. pnpm needs neither.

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

The geometry replaces a `PlaneGeometry(1, 1)`: positions go from -0.5 to 0.5, and it has `uv` and `normal` attributes, so any material with a `map` works. Nothing has to be awaited for the library itself.

**Make the geometry after the texture has loaded.** The constructor reads the pixels immediately, and throws on an image or a texture that is still loading. `new TextureLoader().load(url)` returns such a texture: use `loadAsync` as above, or make the geometry in the `onLoad` callback of `load`.

For `app/assets/cloud.png` and 8 vertices, `areaReduction` is 0.238: 23.8% of the quad is not drawn.

**The defaults leave out the faintest pixels.** A pixel is solid when its alpha, from 0 to 1, is over the `threshold`, which is 0.01. Pixels with an alpha of 1 or 2 out of 255 are under it, and the geometry can leave them out: 215 of them on `cloud.png`. Nobody sees them, but a pixel by pixel comparison with a full quad finds them. For a geometry that cuts nothing, set the threshold to 0, and leave 1 pixel around the sprite if the texture is filtered:

```js
const nothingCut = new DietSpriteGeometry(texture, { threshold: 0, padding: 1 });
```

Its `areaReduction` is 0.186 for `cloud.png`. See [a geometry that cuts nothing](docs/api.md#a-geometry-that-cuts-nothing).

Settings are given as an object, and each of them is optional:

```js
import { DietSpriteGeometry, StackedQuadsGeometry } from "diet-sprite";

// a polygon of 6 vertices at most, with 1 pixel left around the sprite
const polygon = new DietSpriteGeometry(texture, { vertices: 6, padding: 1 });

// 6 stacked quads at most, for a tall or concave sprite
const quads = new StackedQuadsGeometry(texture, { quads: 6 });

// the frame in column 2, row 0 of a flipbook of 8 columns and 8 rows
const frame = new DietSpriteGeometry(texture, { slices: [8, 8], indices: [2, 0] });
```

Every setting is in the [API reference](docs/api.md).

## From the command line

```bash
cargo install --path rust

diet-sprite bake app/assets/cloud.png --out baked/
```

```
image                 slices  frame    shape  geometries  vertices  saved  output
app/assets/cloud.png  1x1     256x256  hull            1         8  23.8%  cloud.json  new
1 of 1 images baked in 0.6 ms: 8 vertices, 23.8% of the pixels saved, 1 new, 0 changed, 0 unchanged
files are in baked/
```

`baked/cloud.json` has the positions, uvs and triangle indices. A folder bakes every `.png` in it, and a flipbook bakes one geometry per frame:

```bash
diet-sprite bake app/assets/ --out baked/
diet-sprite bake app/assets/impostor.png --slices 16x16 --out baked/
```

For a whole project:

| You want | Option |
| --- | --- |
| The folders inside a folder too, with their structure kept under `--out` | `--recursive` |
| Sprites and flipbooks together, the frames read from names like `explosion_8x8.png` | `--slices name` |
| Other options for some images, from a file of patterns | `--overrides bake.txt` |
| A picture of every image with its geometry drawn over it | `--preview previews/` |
| A build that fails when the baked files are not up to date | `--check` |

Every option is in the [command line reference](docs/cli.md). To draw the baked files, see [using baked files in three.js](docs/baked-files-in-three.md).

## Choosing a shape

### Convex polygon, stacked quads or stacked trapezoids

| Convex polygon | Stacked quads | Stacked trapezoids |
| --- | --- | --- |
| ![A convex polygon of 8 vertices around a sprite](docs/images/shape-polygon.png) | ![4 stacked rectangles around the same sprite](docs/images/shape-rectangles.png) | ![4 stacked trapezoids around the same sprite](docs/images/shape-trapezoids.png) |
| 8 vertices, 49.3% of the area saved | 4 quads, 16 vertices, 53.1% saved | 4 quads, 16 vertices, 56.2% saved |

*The same sprite in the three shapes: one frame of `impostor.png`, cut down to the pixels around it. The pictures are [previews](docs/cli.md#previews) written by `diet-sprite bake --preview`.*

| | Convex polygon | Stacked quads |
| --- | --- | --- |
| Library | `DietSpriteGeometry` | `StackedQuadsGeometry` |
| Command line | `--algorithm hull` (default) | `--algorithm quads` |
| Shape | One convex polygon with up to N vertices | Up to N quads stacked top to bottom, each as wide as the sprite is there |
| Good for | Round sprites: clouds, smoke, explosions | Tall and concave sprites: trees, anything with a narrow part |
| Vertices | N (4 to 8 is usually enough) | 4 per quad |

A convex polygon cannot go into a concave part of a sprite: in the first picture, it stays out of the hollow under the head. On a test image of a tree (a 48×24 crown on an 8×32 trunk, in a 64×64 image), a polygon asked for 8 vertices saves 50.0% of the area, and 2 stacked quads, which are 8 vertices, save 65.6%.

The quads are rectangles by default. As **trapezoids**, their left and right sides lean to follow the sprite. A trapezoid has the same 4 vertices as a rectangle, and drew fewer pixels on every sample image that was measured. Keep rectangles when your shader needs vertical sides, or when a `.strips` file has to stay at two numbers per quad.

| | Library | Command line |
| --- | --- | --- |
| Rectangles (default) | `quadShape: "rectangle"` | `--quad-shape rectangle` |
| Trapezoids | `quadShape: "trapezoid"` | `--quad-shape trapezoid` |

The three shapes, in the library:

```js
new DietSpriteGeometry(texture, { vertices: 8 });
new StackedQuadsGeometry(texture, { quads: 4 });
new StackedQuadsGeometry(texture, { quads: 4, quadShape: "trapezoid" });
```

A polygon of 3 vertices is the smallest triangle that is found around the sprite. It is the only polygon that is not kept inside the image. On `impostor.png` it saves 73.9% of the area where 4 vertices save 80.1%. For a sprite that fills its image it draws more than the quad it replaces: `areaReduction` is -0.149 for `cloud.png`.

The [measurements](docs/measurements.md) have every shape on every sample image, at 4, 8 and 16 quads and 3 to 16 vertices.

### Where the stacked quads are cut

| The quads | Library | Command line | Use it when |
| --- | --- | --- | --- |
| Cut where the total area of the frame is the smallest. Fewer quads are returned when the sprite does not need them all. | `quadSplit: "optimal"` (default) | `--split optimal` (default) | You want the fewest pixels drawn. |
| All the same height, over the height of the sprite. | `quadSplit: "uniform"` | `--split uniform` | You want regular quads. It usually draws more pixels than `optimal`. |
| All the same height, on the same rows for every frame. Always exactly N quads. Only their left and right sides change from a frame to the next. | `quadSplit: "grid"` | `--split grid` | The frames of a flipbook must share one vertex layout, for example to move the vertices in a vertex shader. |
| On the same rows for every frame too, but the rows are picked where the frames together have the smallest area. | `quadSplit: "shared"` | `--split shared` | The same, when a longer bake is fine. It drew less than `grid` on every flipbook that was measured. |

The last two are what [`.strips` files](docs/strips-format.md) store.

```js
// the frame in column 3, row 2 of a flipbook of 16 columns and 16 rows:
// 4 quads, on the rows picked for the 256 frames together
new StackedQuadsGeometry(texture, { quads: 4, slices: [16, 16], indices: [3, 2], quadSplit: "shared" });
```

- The library finds the shared rows itself, the first time a geometry needs them, and remembers them for the image and the settings.
- The rows of `grid` are the ones that at least one frame uses, in the library and on the command line: `gridRows: "content"` and `--grid-rows content`, the defaults. `gridRows: "frame"` and `--grid-rows frame` take the whole height of the frame.
- `getSolidRows` and `getSharedCuts` return these rows, for code that needs them. See [the same quads for every frame](docs/api.md#the-same-quads-for-every-frame).

![Four frames of a flipbook, each with 4 quads of the same height](docs/images/cuts-grid.png)

*`--split grid`: 4 quads of the same height, on the same rows in every frame. 82.5% of the area saved.*

![The same four frames, with 4 quads cut on rows picked for all of them](docs/images/cuts-shared.png)

*`--split shared`: still the same rows in every frame, but picked for the four frames together. The first quad is only as tall as the horns. 84.3% saved.*

### Flipbooks

A flipbook is an image cut into a grid of cells, and each cell holds one frame. `slices` is the number of cells as `[columns, rows]`.

| You want | Library | Command line |
| --- | --- | --- |
| One geometry per frame, as tight as possible. | default, with the cell in `indices` | default |
| One geometry per frame, for a flipbook that blends from a frame to the next. | also `coverNextFrame: true` | `--cover-next-frame` |
| One geometry that covers every frame. It is the same for every frame, so nothing changes while the flipbook plays. | `accumulateSprites: true` | `--accumulate` |

```js
// a flipbook of 16 columns and 16 rows, and its frame in column 3, row 2
const one = new DietSpriteGeometry(texture, { slices: [16, 16], indices: [3, 2] });
const blended = new DietSpriteGeometry(texture, { slices: [16, 16], indices: [3, 2], coverNextFrame: true });
const all = new DietSpriteGeometry(texture, { slices: [16, 16], accumulateSprites: true });
```

`coverNextFrame` makes the geometry of a frame cover the frame that follows it too. Without it, a geometry that only fits its own frame cuts into the next frame while the two are blended.

`accumulateSprites` is off unless it is given, in `DietSpriteGeometry`, `StackedQuadsGeometry`, the `PolygonGenerator` and on the command line, where it is `--accumulate`. The only exception is the deprecated form of `DietSpriteGeometry` that takes its settings one after the other, `new DietSpriteGeometry(texture, 8, 0.5, [16, 16])`: it covers every frame unless its sixth argument is `false`, as it always did.

Measured on `app/assets/impostor.png`, 256 frames of 128×128 pixels. The area saved is the average over the frames:

| Shape | Vertices per frame | Area saved |
| --- | --- | --- |
| Convex polygon, 4 vertices | 4 | 80.1% |
| Convex polygon, 8 vertices | 8 | 82.4% |
| 6 stacked quads, `optimal` | 24 | 83.7% |
| 6 stacked trapezoids, `optimal` | 24 | 84.5% |
| 6 stacked quads, `uniform` | up to 24 | 82.3% |
| 6 stacked quads, `grid` | 24 | 80.3% |
| 6 stacked trapezoids, `grid` | 24 | 82.3% |
| 6 stacked quads, `shared` | 24 | 80.7% |
| 6 stacked trapezoids, `shared` | 24 | 82.6% |
| Convex polygon, 8 vertices, covering the next frame | 8 | 79.9% |
| Convex polygon, 8 vertices, one for every frame | 8 | 63.0% |

On this flipbook, rectangles on the same rows in every frame save 3% less of the area than rectangles cut frame by frame, and trapezoids take 2% back. The [measurements](docs/measurements.md) have the other sample images, as the pixels drawn for every solid pixel.

### Flipbooks drawn by one mesh

`--format strips` bakes a small binary table instead of geometries: the left and right side of every stacked quad, for every frame. The quads are on the same rows in every frame, so one mesh plays the whole flipbook, with a vertex shader that reads the sides of the frame to draw from the table.

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --format strips --split shared --out baked/
```

- **It is small.** This file is 4132 bytes for 256 frames of 8 quads. `--bits 4` halves it and draws more of the empty pixels, `--bits 16` doubles it and is exact. `--quad-shape trapezoid` stores 4 numbers per quad where a rectangle has 2.
- **It blends without being baked for it.** The vertex shader merges the quads of the frames it draws. The same file plays one frame at a time, a flipbook that blends to its next frame, and an octahedral impostor that blends three views.

The layout of the file and its shaders are in the [`.strips` format](docs/strips-format.md). The three.js code that draws it, and the impostor, are in [using baked files in three.js](docs/baked-files-in-three.md#play-a-strips-file-with-one-mesh).

### Padding and staying inside

| Setting | Default | Turn it on or off when |
| --- | --- | --- |
| `padding` / `--padding` | 0 | The edges of the sprite look cut. A geometry that fits the solid pixels exactly cuts the soft edge that texture filtering and mipmaps add around them. 1 pixel is enough for a sprite drawn at its own size. A sprite drawn much smaller with mipmaps needs at most about as many pixels as it is times smaller. That is an upper bound, and fewer are often enough: see [the measurements on `cloud.png`](docs/api.md#a-geometry-that-cuts-nothing). |
| `threshold` / `--threshold` | 0.01 | Faint pixels are missing. The default leaves out the pixels with an alpha of 1 or 2 out of 255, and padding does not bring them back. With 0, every pixel that is not fully transparent is solid. |
| `stayInside` / `--no-stay-inside` | on | A polygon of 4 or 5 vertices is often smaller when it is free to leave the image, or its cell of a flipbook. Turn `stayInside` off only when there is nothing but transparency around the sprite: outside its cell, the polygon shows the neighbouring frames. |

### Sprites without transparency

A pixel is solid when its alpha is over the threshold. For images without an alpha channel, something else can be measured.

| The image | Library | Command line |
| --- | --- | --- |
| A sprite on a black background | `filter: "luminance"` or `filter: "value"` | `--filter luminance` or `--filter value` |
| A sprite on a background of one color | `alphaColor: [r, g, b]` | `--transparent-color RRGGBB` |

```js
// an explosion on a black background
new DietSpriteGeometry(texture, { filter: "luminance", threshold: 0.1 });
```

## Documentation

| | |
| --- | --- |
| [API reference](docs/api.md) | The classes of the library, every setting, `getSolidRows`, `getSharedCuts`, the filters. |
| [Command line reference](docs/cli.md) | Every option of `diet-sprite bake`, the overrides file, previews, recipes, the `--json` report, exit codes. |
| [`.json` file format](docs/json-format.md) | What a baked `.json` file contains. |
| [`.strips` file format](docs/strips-format.md) | The binary table of stacked quads, in its two versions, with a reference decoder and the shaders that draw one frame or several blended. |
| [Using baked files in three.js](docs/baked-files-in-three.md) | Load a baked `.json` or `.strips` file into a `BufferGeometry`, play a `.strips` file with one mesh, and draw an octahedral impostor. |
| [A prompt for your coding agent](docs/agent-prompt.md) | Paste it into an agent, in your project: it measures what each sprite would save, picks a technique for each, adds it and checks the result. |
| [Measurements](docs/measurements.md) | What each shape draws on the sample images, and how to measure it again. |
| [How it works](docs/how-it-works.md) | The algorithm, and what the geometry guarantees. |
| [Migrating](docs/migration.md) | What changed for code written against 0.0.1, and for code that gives its settings as positional arguments. |
| [Development](docs/development.md) | Build the WebAssembly module, run the tests, where things live. |

## Test tool

<p align="center">
  <img src="https://github.com/gsimone/diet-sprite/blob/main/_images_/tool.png?raw=true&t=124" />
</p>

You can try your own images and settings at [https://gsim.one/diet-sprite/](https://gsim.one/diet-sprite/). It has an example of each shape and of each way to cover a flipbook, and an octahedral impostor drawn from a baked `.strips` file. The pink tint is what a geometry draws without anything being there. Its source is in [`app/`](app).

## Why

Drawing billboards, clouds and particles is bound by the number of pixels drawn [[1]](#1), so drawing fewer pixels is the goal.
A typical texture has large areas where alpha is 0. Drawing them costs time and adds nothing to the image.
This tool generates a geometry that fits tightly around the solid pixels of the image.

The tradeoff is a few more triangles. That only matters for very small particles, and the geometry is meant to be used with instanced meshes.

This method is based on [Graphics Gems for Games - Findings from Avalanche Studios](https://www.humus.name/Articles/Persson_GraphicsGemsForGames.pdf).
Unreal Engine has a similar tool since [4.11](https://docs.unrealengine.com/4.27/en-US/WhatsNew/Builds/ReleaseNotes/2016/4_11/).

### Citations

- <a id="1">[1]</a> [Graphics Gems for Games - Findings from Avalanche Studios](https://www.humus.name/Articles/Persson_GraphicsGemsForGames.pdf)
