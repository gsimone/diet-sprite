# Migrating from 0.0.1

0.0.1 is the version on npm. This page, like the rest of the documentation, describes the version that comes after it: the code of this repository, which is [published from every commit](development.md#release) without npm. The `package.json` of the package still says 0.0.1, because what is published is named after its commit. The command line tool prints 0.0.0, because the Rust crates are not published.

The geometry is now made by a WebAssembly module, and some of the API changed with it. Settings are now given as an object. Code that only calls `new DietSpriteGeometry(image, vertices, threshold, slices, indices, accumulateSprites)` keeps working without changes, but that form is deprecated, and the geometry it gets is not exactly the same.

- [What breaks](#what-breaks)
- [What changes without breaking](#what-changes-without-breaking), with [the options object](#settings-are-an-options-object)
- [What is new](#what-is-new)
- [From a build made before the release](#from-a-build-made-before-the-release), for code that already uses `StackedQuadsGeometry`

## What breaks

### `filter` is a name, not a function

Before, a function that returns a function:

```ts
// before: this no longer compiles
new PolygonGenerator(image, { filter: (threshold) => (r, g, b, a) => a / 255 > threshold }, 8);
```

Now, `"alpha"`, `"luminance"` or `"value"`:

```ts
new PolygonGenerator(image, { filter: "luminance" });
```

- `checkPointAlpha`, `checkPointLuminance` and `checkPointValue` are still exported. They are now the strings `"alpha"`, `"luminance"` and `"value"`, so `filter: checkPointLuminance` keeps working.
- Calling them, as in `checkPointAlpha(0.5)`, no longer works.
- Filters of your own are no longer possible. A value that is not one of the three names is treated as `"alpha"`.

### Parts of the `PolygonGenerator` are gone

| Gone | Instead |
| --- | --- |
| `getPoints()` | Nothing. The pixels are scanned inside the WebAssembly module. |
| `findSmallestEnclosingCircle()`, `createCircumscribedTriangle()` | Nothing. Ask for 3 `vertices` to get a triangle. It is no longer the one around a circle, see [below](#triangles-are-smaller). |
| `points` | Nothing. It was always empty. The vertices are in `positions`. |
| `debug` | Nothing. The library does not draw anything to the page. |

### Triangles are listed in another order

A convex polygon is now a triangle fan around its first vertex: `0, 1, 2`, `0, 2, 3`, and so on. Before, the triangles came from `earcut`, in another order. They cover the same polygon. Only code that reads `index` and expects the order that `earcut` gave is affected.

### `earcut` is no longer a dependency

It is no longer installed with the package. If your code imports it, add it to your own dependencies.

## What changes without breaking

### Settings are an options object

The settings of `DietSpriteGeometry` were arguments, one after the other. They are now the fields of one object, and each of them is optional.

```ts
// before: still works, deprecated
new DietSpriteGeometry(image, 6, 0.1, [8, 8], [2, 0], false);
```

```ts
new DietSpriteGeometry(image, { vertices: 6, threshold: 0.1, slices: [8, 8], indices: [2, 0] });
```

| # | Argument | Setting | Default |
| --- | --- | --- | --- |
| 2 | `vertices` | `vertices` | `8` |
| 3 | `threshold` | `threshold` | `0.01` |
| 4 | `slices` | `slices` | `[1, 1]` |
| 5 | `indices` | `indices` | `[0, 0]` |
| 6 | `accumulateSprites` | `accumulateSprites` | **`true` as an argument, `false` as a setting** |
| 7 | `stayInside` | `stayInside` | `true` |
| 8 | `coverNextFrame` | `coverNextFrame` | `false` |
| 9 | `padding` | `padding` | `0` |

**Mind `accumulateSprites` when you move a flipbook to the options.** The positional form keeps the default it always had, `true`: with `slices`, it makes one geometry that covers every frame. With the options, the default is `false`, as in the `PolygonGenerator`: the geometry is the one of the cell in `indices`.

| Positional | The same with the options |
| --- | --- |
| `new DietSpriteGeometry(image, 8, 0.5, [16, 16])` | `new DietSpriteGeometry(image, { threshold: 0.5, slices: [16, 16], accumulateSprites: true })` |
| `new DietSpriteGeometry(image, 8, 0.5, [16, 16], [3, 2], false)` | `new DietSpriteGeometry(image, { threshold: 0.5, slices: [16, 16], indices: [3, 2] })` |

- The positional form is the one that is used when the second argument is a number. In JavaScript, `undefined` in its place is taken as no options, and the arguments after it are ignored.
- `filter`, `alphaColor` and `scale` only exist as settings.
- `geometry.settings` no longer holds the defaults: it holds what was given, without `vertices`, which is in `geometry.vertices`.

The `PolygonGenerator` takes `vertices` with the other settings. Its third argument still works, and overrides `vertices` when both are given. Its second argument is now optional, and its first can be a texture.

```ts
// before: still works
new PolygonGenerator(image, { threshold: 0.5 }, 6);
```

```ts
new PolygonGenerator(image, { threshold: 0.5, vertices: 6 });
```

### `userData.areaReduction`

`geometry.userData.reduction` is now also `geometry.userData.areaReduction`, the name it has in the `PolygonGenerator` and in the baked files. Both hold the same number. Use `areaReduction`.

### An image that has not loaded says so

Making a geometry from an image or a texture that is still loading throws an error that tells what to do:

```
diet-sprite: the image has no pixels to read. An image or a texture that is still loading is empty: make the geometry once it has loaded, in the callback of the loader or after `await image.decode()`.
```

0.0.1 failed there too, with an error from the canvas that did not name the cause. Make the geometry in the callback of the loader, or after `await loader.loadAsync(url)`.

### More versions of three.js

The `three` peer dependency is `>=0.139.0`. It was `^0.139.2`, which only allowed 0.139.x.

### Convex polygons are a little larger

- A polygon now covers every solid pixel entirely. Before, the pixels on the right and bottom edges of a sprite could be left out.
- A polygon no longer leaves the image, or its cell of a flipbook. Before, it could show the neighbouring cells.

Both make the polygon larger, mostly with 4 or 5 vertices. A new search for the smallest polygon takes some of it back. `userData.areaReduction` for `app/assets/cloud.png`:

| `vertices` | 0.0.1 | Now | Now, with `stayInside` off |
| --- | --- | --- | --- |
| 3 | -0.510 | -0.149 | -0.149 |
| 4 | 0.122 | 0.082 | 0.117 |
| 5 | 0.198 | 0.178 | 0.190 |
| 8 | 0.253 | 0.238 | 0.245 |

To let the polygon leave the image as before, turn the new `stayInside` setting off.

```ts
new DietSpriteGeometry(image, { vertices: 4, stayInside: false });
```

### Triangles are smaller

With 3 vertices, the geometry was a triangle with three equal sides around the smallest circle that holds the sprite. It is now the smallest triangle that is found around the sprite, of any shape. It covers the sprite as before, draws much less, and its vertices are somewhere else. It still leaves the image, with or without `stayInside`.

A `vertices` under 3 is taken as 3.

### Nothing to load

The WebAssembly module is inside the bundle and is compiled the first time a geometry is made. There is no file to serve and nothing to await.

## What is new

| | |
| --- | --- |
| `StackedQuadsGeometry`, and `algorithm: "stacked-quads"` | Quads stacked top to bottom, for tall and concave sprites. |
| `quads`, `quadSplit`, `gridRows` | How many quads, and where they are cut. |
| `quadShape: "trapezoid"` | Quads whose left and right sides lean to follow the sprite: the same 4 vertices, fewer pixels drawn. |
| `quadSplit: "grid"` and `quadSplit: "shared"` | The same quads on the same rows for every frame of a flipbook: of the same height, or cut where the frames together are the smallest. |
| `getSolidRows`, `getSharedCuts` | The rows that `grid` and `shared` use, for code that needs them. |
| `filter` and `alphaColor` in `DietSpriteGeometry` | Sprites without an alpha channel no longer need the `PolygonGenerator`. |
| A canvas or an `ImageBitmap` as the image | The first argument can be an `HTMLCanvasElement`, an `ImageBitmap` or an `OffscreenCanvas`, as well as an `HTMLImageElement`, or a texture that holds any of them. |
| `Options`, `DietSpriteOptions`, `StackedQuadsOptions`, `SpriteImage` | The types of the options and of the images. |
| `stayInside` | Keep the polygon inside its image or cell. On by default. |
| `coverNextFrame` | Cover the next frame too, for flipbooks that blend. |
| `padding` | Leave pixels around the sprite for texture filtering and mipmaps. |
| The `diet-sprite` command line | Bake folders of images offline, to `.json` or `.strips` files. |

All of it is described in the [API reference](api.md) and the [command line reference](cli.md).

## From a build made before the release

`StackedQuadsGeometry` and the settings that came with it were in the repository before they were released, with another API. Code written against that state has more to change.

### `StackedQuadsGeometry` takes options only

Its positional form is gone.

```ts
// before: no longer compiles
new StackedQuadsGeometry(image, 6, 0.5, [16, 16], [3, 2], false, "grid", false, undefined, 1, "trapezoid");
```

```ts
new StackedQuadsGeometry(image, {
  quads: 6,
  threshold: 0.5,
  slices: [16, 16],
  indices: [3, 2],
  quadSplit: "grid",
  padding: 1,
  quadShape: "trapezoid",
});
```

**In JavaScript the old call does not throw.** A number in second place is the number of quads, and the arguments after it are ignored.

| # | Argument | Setting |
| --- | --- | --- |
| 2 | `quads` | `quads` |
| 3 | `threshold` | `threshold` |
| 4 | `slices` | `slices` |
| 5 | `indices` | `indices` |
| 6 | `accumulateSprites` | `accumulateSprites` |
| 7 | `quadSplit` | `quadSplit` |
| 8 | `coverNextFrame` | `coverNextFrame` |
| 9 | `gridRows` | `gridRows` |
| 10 | `padding` | `padding` |
| 11 | `quadShape` | `quadShape` |

### `accumulateSprites` is off by default

It was `true` in `StackedQuadsGeometry` and `false` in the `PolygonGenerator`. It is now `false` in both, and in the options of `DietSpriteGeometry`. For one geometry that covers every frame of a flipbook, ask for it:

```ts
new StackedQuadsGeometry(image, { slices: [16, 16], accumulateSprites: true });
```

Only the [positional form](#settings-are-an-options-object) of `DietSpriteGeometry` still has `true` as its default.

### The `grid` split is over the rows that the frames use

Without `gridRows`, the quads of the `grid` split were over the whole height of the cell. They are now over the rows that have solid pixels in at least one frame: `gridRows: "content"`, the new default, which is what the command line does. Code that gave the result of `getSolidRows` as `gridRows` can stop doing it.

```ts
// before: still works
const gridRows = getSolidRows(image, { slices, threshold: 0.5 });
new StackedQuadsGeometry(image, { threshold: 0.5, slices, indices: [3, 2], quadSplit: "grid", gridRows });
```

```ts
new StackedQuadsGeometry(image, { threshold: 0.5, slices, indices: [3, 2], quadSplit: "grid" });
```

For the whole height, as before:

```ts
new StackedQuadsGeometry(image, { threshold: 0.5, slices, indices: [3, 2], quadSplit: "grid", gridRows: "frame" });
```

### `quadSplit: "shared"` finds its cuts

The cuts of `getSharedCuts` no longer have to be given as the `gridRows` of the `grid` split. `shared` is a split of its own: the library finds the cuts the first time, and remembers them for the image and the settings.

```ts
// before: still works
const cuts = getSharedCuts(image, { slices, threshold: 0.5, quads: 6 });
new StackedQuadsGeometry(image, { quads: 6, threshold: 0.5, slices, indices: [3, 2], quadSplit: "grid", gridRows: cuts });
```

```ts
new StackedQuadsGeometry(image, { quads: 6, threshold: 0.5, slices, indices: [3, 2], quadSplit: "shared" });
```

Keep `getSharedCuts` when the flipbook is on a canvas, for which nothing is remembered, or when you need the rows themselves. See [finding the rows yourself](api.md#finding-the-rows-yourself).

### The rest

| Before | Now |
| --- | --- |
| An image or a texture that had not loaded gave an empty geometry. | [It throws](#an-image-that-has-not-loaded-says-so). |
| `new PolygonGenerator(img, settings, vertices)`, with all three required, and an `HTMLImageElement` only. | `vertices` is a setting, the last two arguments are optional, and the first can be a texture. |
| `DietSpriteGeometry` could not take a `filter` or an `alphaColor`. | Both are settings of the two geometry classes. |
| `StackedQuadsGeometry` did not keep its arguments and had no `build()`. | It has `image`, `settings` and `build()`, like `DietSpriteGeometry`. |
| `userData.reduction` | `userData.areaReduction`. The old name still holds the same number. |
