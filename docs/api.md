# API reference

Everything the `diet-sprite` npm package exports.

```ts
import {
  DietSpriteGeometry,
  StackedQuadsGeometry,
  PolygonGenerator,
  getSolidRows,
  getSharedCuts,
} from "diet-sprite";
```

- [Before you start](#before-you-start)
- [`DietSpriteGeometry`](#dietspritegeometry): a convex polygon
- [`StackedQuadsGeometry`](#stackedquadsgeometry): quads stacked top to bottom
- [What a geometry contains](#what-a-geometry-contains)
- [Flipbooks](#flipbooks)
- [`PolygonGenerator`](#polygongenerator): the buffers without three.js objects
- [`Settings`](#settings): every setting
- [`getSolidRows`](#getsolidrows)
- [`getSharedCuts`](#getsharedcuts)
- [Filters](#filters)
- [Types](#types)
- [Reading pixels](#reading-pixels)
- [Deprecated](#deprecated)

## Before you start

**The image has to be loaded.** The constructors read its pixels immediately. An image or a texture that is still loading has no pixels, and the constructor throws:

```
diet-sprite: the image has no pixels to read. An image or a texture that is still loading is empty: make the geometry once it has loaded, in the callback of the loader or after `await image.decode()`.
```

```ts
import { DietSpriteGeometry } from "diet-sprite";
import { TextureLoader } from "three";

// throws: load() returns the texture before its image has arrived
const loading = new TextureLoader().load("cloud.png");
new DietSpriteGeometry(loading);

// works: the texture has loaded
const texture = await new TextureLoader().loadAsync("cloud.png");
new DietSpriteGeometry(texture);

// works too: the callback runs once the texture has loaded
new TextureLoader().load("cloud.png", (loaded) => {
  mesh.geometry = new DietSpriteGeometry(loaded);
});
```

- **Any image that a canvas can draw.** An `HTMLImageElement`, an `HTMLCanvasElement`, an `ImageBitmap`, an `OffscreenCanvas`, or a texture whose `image` is one of them. This is the [`SpriteImage`](#types) type. A `<video>` is not one: draw its frame on a canvas first.
- **The image has to be readable by a canvas.** The pixels are read with a 2D canvas, so an image from another origin needs CORS headers.
- **It needs a document.** The canvas is made with `document.createElement`, so the library does not run in a Web Worker or in Node. To make geometry without a browser, use the [command line tool](cli.md).
- **Nothing has to be awaited** for the library itself. The WebAssembly module is inside the bundle and is compiled the first time a geometry is made.
- **Settings are given as an object.** Every setting is optional and has the same name and the same default in `DietSpriteGeometry`, `StackedQuadsGeometry` and the `PolygonGenerator`.
- `three` is a peer dependency, `>=0.139.0`.

## `DietSpriteGeometry`

A `BufferGeometry` with one convex polygon around the solid pixels.

```ts
new DietSpriteGeometry(imageOrTexture);
new DietSpriteGeometry(imageOrTexture, { vertices: 6, padding: 1 });
new DietSpriteGeometry(imageOrTexture, { slices: [8, 8], indices: [2, 0] });
```

| Argument | Type | What it does |
| --- | --- | --- |
| `imageOrTexture` | `SpriteImage \| Texture` | A loaded image, a canvas, an `ImageBitmap`, or a texture that holds one. |
| `options` | `DietSpriteOptions` | The settings below. Optional, and so is each of them. |

| Setting | Type | Default | What it does |
| --- | --- | --- | --- |
| `vertices` | `number` | `8` | The largest number of vertices of the polygon. Fewer are returned when the sprite needs fewer. A number under 3 is taken as 3. 3 gives a triangle: the smallest one that is found around the sprite, which is not kept inside the image. |
| `threshold` | `number` | `0.01` | A pixel is solid when what the `filter` measures in it, from 0 to 1, is over this. The default leaves out the pixels with an alpha of 1 or 2 out of 255: see [a geometry that cuts nothing](#a-geometry-that-cuts-nothing). |
| `filter` | `"alpha" \| "luminance" \| "value"` | `"alpha"` | What is measured in a pixel. See [Filters](#filters). |
| `alphaColor` | `[number, number, number]` | none | A color that is never solid, as red, green and blue from 0 to 255. See [`alphaColor`](#settings). |
| `padding` | `number` | `0` | The pixels left around the solid pixels, for the soft edge that texture filtering adds. See [`padding`](#settings). |
| `stayInside` | `boolean` | `true` | Keep the polygon inside the image, or inside its cell. A triangle is never kept inside. See [`stayInside`](#settings). |
| `slices` | `[number, number]` | `[1, 1]` | The cells of a flipbook, as `[columns, rows]`. |
| `indices` | `[number, number]` | `[0, 0]` | The cell to make the geometry for, as `[column, row]` from the top left. |
| `accumulateSprites` | `boolean` | `false` | Make one geometry that covers every frame of the flipbook, instead of the geometry of the cell in `indices`. See [Flipbooks](#flipbooks). |
| `coverNextFrame` | `boolean` | `false` | Make the geometry cover the next frame too. Does nothing when `accumulateSprites` is `true`. |
| `scale` | `number` | `1` | Only changes the number in `userData.areaReduction`. See [`scale`](#settings). |

```ts
import { DietSpriteGeometry } from "diet-sprite";
import { Mesh, MeshBasicMaterial, TextureLoader } from "three";

const texture = await new TextureLoader().loadAsync("cloud.png");

// 6 vertices, alpha over 0.1, 1 pixel of padding
const geometry = new DietSpriteGeometry(texture, { vertices: 6, threshold: 0.1, padding: 1 });
const mesh = new Mesh(geometry, new MeshBasicMaterial({ map: texture, transparent: true }));
```

The geometry keeps what it was made from in `image`, `vertices` and `settings`. `build()` makes the attributes again from them:

```ts
geometry.vertices = 5;
geometry.settings.threshold = 0.5;
geometry.build();
```

`settings` holds the options without `vertices`. To change the number of vertices, set `geometry.vertices`: `build()` does not read `geometry.settings.vertices`.

### With react-three-fiber

`useTexture` suspends until the texture has loaded, so the geometry can be made right after it.

```tsx
import { useMemo } from "react";
import { useTexture } from "@react-three/drei";
import { DietSpriteGeometry } from "diet-sprite";

function Cloud() {
  const texture = useTexture("cloud.png");
  const geometry = useMemo(() => new DietSpriteGeometry(texture, { vertices: 8 }), [texture]);

  return (
    <mesh geometry={geometry}>
      <meshBasicMaterial map={texture} transparent />
    </mesh>
  );
}
```

### Deprecated positional form

The settings used to be arguments, one after the other. This form still works and is marked `@deprecated`:

```ts
new DietSpriteGeometry(
  imageOrTexture,
  vertices,
  threshold,
  slices,
  indices,
  accumulateSprites,
  stayInside,
  coverNextFrame,
  padding
);
```

- It is the form that is used when the second argument is a number.
- **`accumulateSprites` is `true` by default in this form**, as it always was. With `slices`, it makes one geometry that covers every frame, unless the sixth argument is `false`. With the options, the default is `false`.
- The other defaults are the ones of the options.
- It has no place for `filter`, `alphaColor` or `scale`.

```ts
// deprecated: one geometry that covers the 256 frames
new DietSpriteGeometry(texture, 8, 0.5, [16, 16]);

// the same with the options
new DietSpriteGeometry(texture, { threshold: 0.5, slices: [16, 16], accumulateSprites: true });
```

The [migration notes](migration.md#settings-are-an-options-object) have every argument next to its setting.

## `StackedQuadsGeometry`

A `BufferGeometry` made of quads stacked on top of each other, each as wide as the sprite is at its height. It follows tall and concave sprites, like trees, closer than a convex polygon can.

```ts
new StackedQuadsGeometry(imageOrTexture);
new StackedQuadsGeometry(imageOrTexture, { quads: 6, quadShape: "trapezoid" });
new StackedQuadsGeometry(imageOrTexture, { slices: [8, 8], indices: [2, 0], quadSplit: "shared" });
new StackedQuadsGeometry(imageOrTexture, 6); // a number is the number of quads
```

| Argument | Type | What it does |
| --- | --- | --- |
| `imageOrTexture` | `SpriteImage \| Texture` | A loaded image, a canvas, an `ImageBitmap`, or a texture that holds one. |
| `options` | `StackedQuadsOptions \| number` | The settings below. Optional, and so is each of them. A number is the same as `{ quads: number }`. |

| Setting | Type | Default | What it does |
| --- | --- | --- | --- |
| `quads` | `number` | `8` | The largest number of quads. With the `optimal` and `uniform` splits, fewer are returned when the sprite does not need them all. Not used when `gridRows` has more than two rows. |
| `quadShape` | `"rectangle" \| "trapezoid"` | `"rectangle"` | `rectangle`: the left and right sides of a quad are vertical. `trapezoid`: they lean to follow the sprite. The same 4 vertices per quad, fewer pixels drawn. |
| `quadSplit` | `"optimal" \| "uniform" \| "grid" \| "shared"` | `"optimal"` | Where the quads are cut. `grid` and `shared` put the quads on the same rows in every frame of a flipbook. See [`quadSplit`](#settings). |
| `gridRows` | `"content" \| "frame" \| number[]` | `"content"` | For the `grid` split, the rows that the quads are on. See [`gridRows`](#gridrows). |
| `threshold` | `number` | `0.01` | A pixel is solid when what the `filter` measures in it, from 0 to 1, is over this. The default leaves out the pixels with an alpha of 1 or 2 out of 255: see [a geometry that cuts nothing](#a-geometry-that-cuts-nothing). |
| `filter` | `"alpha" \| "luminance" \| "value"` | `"alpha"` | What is measured in a pixel. See [Filters](#filters). |
| `alphaColor` | `[number, number, number]` | none | A color that is never solid, as red, green and blue from 0 to 255. See [`alphaColor`](#settings). |
| `padding` | `number` | `0` | The pixels left around the solid pixels, for the soft edge that texture filtering adds. See [`padding`](#settings). |
| `slices` | `[number, number]` | `[1, 1]` | The cells of a flipbook, as `[columns, rows]`. |
| `indices` | `[number, number]` | `[0, 0]` | The cell to make the geometry for, as `[column, row]` from the top left. |
| `accumulateSprites` | `boolean` | `false` | Make one geometry that covers every frame of the flipbook, instead of the geometry of the cell in `indices`. See [Flipbooks](#flipbooks). |
| `coverNextFrame` | `boolean` | `false` | Make the geometry cover the next frame too. Does nothing when `accumulateSprites` is `true`. |
| `scale` | `number` | `1` | Only changes the number in `userData.areaReduction`. See [`scale`](#settings). |

```ts
import { StackedQuadsGeometry } from "diet-sprite";

// up to 6 quads around a tree, with a pixel around it for texture filtering
const geometry = new StackedQuadsGeometry(texture, { quads: 6, padding: 1 });

// the same, with sides that lean to follow the tree
const leaning = new StackedQuadsGeometry(texture, { quads: 6, padding: 1, quadShape: "trapezoid" });
```

For `app/assets/cloud.png`, the first one has an `areaReduction` of 0.213 and the second 0.255.

Like `DietSpriteGeometry`, it keeps what it was made from in `image` and `settings`, and `build()` makes the attributes again from them:

```ts
geometry.settings.quadShape = "trapezoid";
geometry.build();
```

There is no `stayInside` here, since quads never leave the image. There is no positional form either.

## What a geometry contains

| | |
| --- | --- |
| `position` | `x, y, z` for every vertex. `x` and `y` go from -0.5 to 0.5 over the image, or over the cell of a flipbook. `y` points up. `z` is 0. |
| `uv` | `u, v` for every vertex, in the whole image. `v` points up, as three.js expects with its default `texture.flipY`. |
| `normal` | `0, 0, 1` for every vertex. |
| index | Triangles, counter clockwise when seen from +z. |
| `userData.areaReduction` | The share of the image, or of the cell, that the geometry does not cover. 0.25 means a quarter fewer pixels than a full quad. It is also the share of the pixels that the GPU no longer draws: in a render at the size of the image, the pixels drawn for the geometry match it within 0.1%. It is negative when the geometry is larger than the quad, which happens with triangles. |
| `userData.reduction` | The same number, under the name it had first. Use `areaReduction`. |

- The geometry has the size of a `PlaneGeometry(1, 1)` whatever the size of the image. For an image that is not square, scale the mesh: `mesh.scale.set(image.width / image.height, 1, 1)`.
- A convex polygon is a triangle fan around its first vertex.
- Each quad has 4 vertices, in the order top left, top right, bottom left, bottom right, and 2 triangles. Quads go from top to bottom. A trapezoid has the same vertices: its top and bottom sides are horizontal, and its two left vertices do not have the same `x`, nor do its two right ones.
- A loaded image without solid pixels gives a geometry without vertices, and an `areaReduction` of 1. With the `grid` split, and with `shared` on a flipbook, it gives the usual number of quads, all without width. An image that has not loaded is something else: [it throws](#before-you-start).
- A triangle, and a polygon made with `stayInside` off, can have positions outside -0.5 to 0.5 and uvs outside the cell.
- For a cell of a flipbook, the uv of a vertex inside its cell is `position.xy + 0.5`. The `uv` attribute is that, moved to the cell: `u = (column + x + 0.5) / columns` and `v = 1 - (row + 0.5 - y) / rows`.

## Flipbooks

A flipbook is an image cut into a grid of cells, and each cell holds one frame. `slices` is `[columns, rows]`, and `indices` is the cell `[column, row]`, counted from the top left. Frames are ordered left to right, then top to bottom.

### One geometry per frame

This is the default: with `slices`, a geometry is the one of the cell in `indices`.

```ts
const slices: [number, number] = [16, 16];
const geometries: DietSpriteGeometry[] = [];

for (let row = 0; row < slices[1]; row++) {
  for (let column = 0; column < slices[0]; column++) {
    geometries.push(new DietSpriteGeometry(texture, { slices, indices: [column, row] }));
  }
}

// to show frame 37
mesh.geometry = geometries[37];
```

The uvs of each geometry already point at its cell of the image, so the material is the one of a single sprite: the whole texture as its `map`, without an offset or a repeat. To play the flipbook, give the mesh the geometry of the frame that the time calls for:

```ts
import { BufferGeometry, Mesh, MeshBasicMaterial } from "three";

const material = new MeshBasicMaterial({ map: texture, transparent: true });

// typed as any geometry: a mesh made with one class of geometry doesn't take another one after
const mesh = new Mesh<BufferGeometry, MeshBasicMaterial>(geometries[0], material);
scene.add(mesh);

const framesPerSecond = 12;
let start: number | undefined;

renderer.setAnimationLoop((time) => {
  // counted from the first call: its time can be earlier than the one read while setting up
  start ??= time;

  const frame = Math.floor(((time - start) / 1000) * framesPerSecond) % geometries.length;

  mesh.geometry = geometries[frame];
  renderer.render(scene, camera);
});
```

For a flipbook that blends from a frame to the next, add `coverNextFrame`. The geometry of a frame then covers the frame after it too. The frame after the last one is the first.

```ts
const blended = new DietSpriteGeometry(texture, {
  slices,
  indices: [3, 2],
  coverNextFrame: true,
});
```

For 256 frames this is 256 geometries made in the browser. To do it once in a build step, [bake them](cli.md) and [load the result](baked-files-in-three.md).

#### Blend to the next frame

The `uv` attribute of a geometry points to the cell of its own frame. The next frame is at the same place in the next cell, so it is sampled at `uv + nextOffset`, where `nextOffset` goes from one cell to the other.

```ts
import { Mesh, ShaderMaterial, Vector2 } from "three";
import { DietSpriteGeometry } from "diet-sprite";

const [columns, rows] = [16, 16];
const frames = columns * rows;

// one geometry per frame, each covering the next frame too
const geometries = Array.from(
  { length: frames },
  (_, frame) =>
    new DietSpriteGeometry(texture, {
      slices: [columns, rows],
      indices: [frame % columns, Math.floor(frame / columns)],
      coverNextFrame: true,
    })
);

const material = new ShaderMaterial({
  transparent: true,
  uniforms: {
    map: { value: texture },
    nextOffset: { value: new Vector2() }, // from the cell of the frame to the cell of the next one
    blend: { value: 0 }, // 0 is the frame, 1 is the next one
  },
  vertexShader: /* glsl */ `
    varying vec2 vUv;

    void main() {
      vUv = uv;
      gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
    }
  `,
  fragmentShader: /* glsl */ `
    uniform sampler2D map;
    uniform vec2 nextOffset;
    uniform float blend;

    varying vec2 vUv;

    void main() {
      gl_FragColor = mix(texture2D(map, vUv), texture2D(map, vUv + nextOffset), blend);
      #include <colorspace_fragment>
    }
  `,
});

const flipbook = new Mesh(geometries[0], material);

/** `time` is in frames: 37.25 is frame 37, a quarter of the way to frame 38. */
function show(time: number) {
  const frame = Math.floor(time) % frames;
  const next = (frame + 1) % frames; // the first frame follows the last

  // u follows the columns. v points up and the rows go down, hence the minus
  material.uniforms.nextOffset.value.set(
    ((next % columns) - (frame % columns)) / columns,
    -(Math.floor(next / columns) - Math.floor(frame / columns)) / rows
  );
  material.uniforms.blend.value = time % 1;
  flipbook.geometry = geometries[frame];
}
```

- The offset is not always one cell to the right. From the last frame of a row, the next one is at the start of the row below: `u` goes back by `columns - 1` cells and `v` goes down by one. From the last frame of the flipbook, the next one is the first. Taking the column and the row of both frames, as above, covers the three cases.
- `coverNextFrame` is what makes this work. Without it, the geometry of a frame cuts the parts of the next frame that it does not cover, and they pop in when the frame changes.
- `#include <colorspace_fragment>` converts the color for the screen, as `MeshBasicMaterial` does. Before r154 of three.js its name is `<encodings_fragment>`.
- The same material draws stacked quads, and geometries [baked](baked-files-in-three.md#play-a-flipbook) with `--cover-next-frame`.

### One geometry for the whole flipbook

With `accumulateSprites`, every frame is drawn on top of the others before the geometry is made, so the geometry covers all of them.

```ts
const slices: [number, number] = [16, 16];

const geometry = new DietSpriteGeometry(texture, { slices, accumulateSprites: true });
```

The shape does not depend on `indices`. The `uv` attribute does: it points to the cell given by `indices`, the top left one by default.

`accumulateSprites` is `false` by default in `DietSpriteGeometry`, in `StackedQuadsGeometry` and in the `PolygonGenerator`. The only exception is the [deprecated positional form](#deprecated-positional-form) of `DietSpriteGeometry`, where it is `true`.

### The same quads for every frame

With the `shared` and `grid` splits, every frame has the same number of quads on the same rows, and only their left and right sides change. This is what a flipbook needs when its frames must share one vertex layout, for example to move the vertices in a vertex shader.

**Cuts picked for the flipbook.** With `quadSplit: "shared"`, the rows are the ones that make the quads of all the frames together the smallest. The quads are not as tall as each other.

```ts
import { StackedQuadsGeometry } from "diet-sprite";

const slices: [number, number] = [16, 16];

// the frame in column 3, row 2
const geometry = new StackedQuadsGeometry(texture, {
  quads: 6,
  slices,
  indices: [3, 2],
  quadSplit: "shared",
});
```

The library reads every frame to find the rows, the first time a geometry asks for them. It remembers them for the image and the settings, so the geometries of the other frames do not look for them again. See [what is remembered](#reading-pixels).

The rows are picked for the geometries as they are made: with their `quads`, their `quadShape`, their `padding` and their `coverNextFrame`. With `coverNextFrame`, the quads of a frame cover the next frame too, and the rows are the best ones for these wider quads. Give the same settings to every frame.

With trapezoids, the rows are picked for trapezoids:

```ts
const leaning = new StackedQuadsGeometry(texture, {
  quads: 6,
  slices,
  indices: [3, 2],
  quadSplit: "shared",
  quadShape: "trapezoid",
});
```

On a single sprite, or with `accumulateSprites`, there is one geometry and nothing to share: `shared` is then the same as `optimal`.

**Quads of the same height.** With `quadSplit: "grid"`, the quads share their rows equally.

```ts
const sameHeight = new StackedQuadsGeometry(texture, {
  quads: 6,
  slices,
  indices: [3, 2],
  quadSplit: "grid",
});
```

#### `gridRows`

The rows that the quads of the `grid` split are on. The other splits do not use it.

| `gridRows` | The rows |
| --- | --- |
| `"content"` (default) | The rows that have solid pixels in at least one frame, shared equally between the quads. No quad is spent on rows that every frame leaves empty. These are the rows that [`getSolidRows`](#getsolidrows) returns, and what the command line does by default. They are found once and remembered, like the rows of `shared`. |
| `"frame"` | The whole height of the cell, shared equally, whatever is in it. |
| `[top, bottom]` | These two rows of the cell, in pixels from the top, shared equally. `bottom` is not included. |
| More than two rows | The cuts themselves: the row where each quad starts, then the row where the last one ends. There is a quad between each row and the next, whatever `quads` is. |

```ts
// 6 quads over the whole height of the cell
const whole = new StackedQuadsGeometry(texture, {
  quads: 6,
  slices,
  indices: [3, 2],
  quadSplit: "grid",
  gridRows: "frame",
});
```

Measured on `app/assets/impostor.png`, 256 frames, 6 quads, as the average `areaReduction` of the frames:

| `quadSplit` | Rectangles | Trapezoids |
| --- | --- | --- |
| `"grid"`, with `gridRows: "frame"` | 0.762 | 0.799 |
| `"grid"` | 0.803 | 0.823 |
| `"shared"` | 0.807 | 0.826 |

The command line does the same with `--split grid` and `--split shared`. There is more on the choice in [choosing a shape](../README.md#where-the-stacked-quads-are-cut) and in the [measurements](measurements.md).

#### Finding the rows yourself

[`getSolidRows`](#getsolidrows) returns the rows of `"content"`, and [`getSharedCuts`](#getsharedcuts) the rows of `shared`. The geometries do not need them. Call them when:

- you need the rows themselves, for example to give them to a shader;
- the image is a canvas. A canvas can be drawn on between two calls, so nothing is remembered for it: with `shared`, or with `grid` and `"content"`, every geometry reads every frame again. Find the rows once and give them as `gridRows`.

```ts
import { StackedQuadsGeometry, getSharedCuts } from "diet-sprite";

const slices: [number, number] = [16, 16];
const options = { quads: 6, slices };

const cuts = getSharedCuts(canvas, options); // once for the flipbook

// the same geometry as with quadSplit: "shared"
const geometry = new StackedQuadsGeometry(canvas, {
  ...options,
  indices: [3, 2],
  quadSplit: "grid",
  gridRows: cuts,
});
```

## `PolygonGenerator`

Makes the buffers of a geometry, without making a three.js object. The geometry classes use it. Use it directly when you fill a geometry of your own, or to pick the algorithm with a setting.

```ts
new PolygonGenerator(imageOrTexture, options);
```

| Argument | Type | What it does |
| --- | --- | --- |
| `imageOrTexture` | `SpriteImage \| Texture` | A loaded image, a canvas, an `ImageBitmap`, or a texture that holds one. |
| `options` | `Options` | Any of the [`Settings`](#settings). Optional: the defaults when left out. |
| `vertices` | `number` | The former place of `options.vertices`. Optional. It still works, and overrides `options.vertices` when both are given. |

After construction:

| Property | Type | |
| --- | --- | --- |
| `positions` | `Float32Array` | `x, y, z` for every vertex. |
| `uv` | `Float32Array` | `u, v` for every vertex. |
| `index` | `Uint32Array` | Three vertices for every triangle. |
| `data.areaReduction` | `number` | The share of the image, or of the cell, that the geometry does not cover. |
| `settings` | `Settings` | The settings that were used, defaults included. |
| `imageData` | `ImageData` | The pixels that were read. |
| `vertices` | `number` | `settings.vertices`. |

```ts
import { BufferAttribute, BufferGeometry } from "three";
import { PolygonGenerator } from "diet-sprite";

// an explosion on a black background, without an alpha channel
const polygon = new PolygonGenerator(image, { filter: "luminance", threshold: 0.1, vertices: 8 });

const geometry = new BufferGeometry();
geometry.setAttribute("position", new BufferAttribute(polygon.positions, 3));
geometry.setAttribute("uv", new BufferAttribute(polygon.uv, 2));
geometry.setIndex(new BufferAttribute(polygon.index, 1));
```

## `Settings`

Every setting, for both algorithms. The `PolygonGenerator` takes any of them, as `Options`, which is `Partial<Settings>`. The geometry classes take the ones of their shape, and set `algorithm` themselves:

| Type | The settings |
| --- | --- |
| `DietSpriteOptions` | `Options` without `algorithm`, `quads`, `quadSplit`, `quadShape` and `gridRows`. |
| `StackedQuadsOptions` | `Options` without `algorithm`, `vertices` and `stayInside`. |

| Field | Type | Default | What it does |
| --- | --- | --- | --- |
| `vertices` | `number` | `8` | For `convex-hull`. The largest number of vertices of the polygon. A number under 3 is taken as 3, the triangle. |
| `threshold` | `number` | `0.01` | A pixel is solid when what the `filter` measures in it, from 0 to 1, is over this. With the `alpha` filter and the default, a pixel is solid from an alpha of 3 out of 255: the pixels with an alpha of 1 or 2 are not, and the geometry can leave them out. With 0, every pixel that is not fully transparent is solid. See [a geometry that cuts nothing](#a-geometry-that-cuts-nothing). |
| `filter` | `"alpha" \| "luminance" \| "value"` | `"alpha"` | What is measured in a pixel. See [Filters](#filters). |
| `alphaColor` | `[number, number, number]` | none | A color that is never solid, as red, green and blue from 0 to 255. For images that use a color instead of transparency. A pixel matches when its distance to the color is `threshold` or less, where 0 is the same color and 1 is black against white. |
| `slices` | `[number, number]` | `[1, 1]` | The cells of a flipbook, as `[columns, rows]`. |
| `indices` | `[number, number]` | `[0, 0]` | The cell to make the geometry for, as `[column, row]` from the top left. |
| `accumulateSprites` | `boolean` | `false` | Make one geometry that covers every frame of the flipbook, instead of the geometry of the cell in `indices`. |
| `coverNextFrame` | `boolean` | `false` | Make the geometry of a frame cover the frame that follows it as well, the first one following the last. Does nothing when `accumulateSprites` is `true`, or when there is a single cell. With `quadSplit: "shared"`, the rows are picked for it too. To draw the two frames, see [blend to the next frame](#blend-to-the-next-frame). |
| `padding` | `number` | `0` | The number of pixels left around the solid pixels, in every direction but never out of the image or the cell. A whole number. It is for the soft edge that texture filtering and mipmaps add around the solid pixels: 1 is enough for a sprite drawn at its own size, and a sprite drawn much smaller with mipmaps needs at most about as many pixels as it is times smaller. It does not bring back the pixels that are under the `threshold`, which can be further away than the padding. |
| `algorithm` | `"convex-hull" \| "stacked-quads"` | `"convex-hull"` | The shape: one convex polygon, or quads stacked top to bottom. |
| `stayInside` | `boolean` | `true` | For `convex-hull`. Keeps the polygon inside the image, or inside its cell, so that it cannot show the cells next to it. Without it the polygon can be smaller when it has few vertices. A triangle is never kept inside: with 3 vertices, the geometry is the smallest triangle that is found around the sprite. |
| `quads` | `number` | `8` | For `stacked-quads`. The largest number of quads. |
| `quadSplit` | `"optimal" \| "uniform" \| "grid" \| "shared"` | `"optimal"` | For `stacked-quads`. `optimal` cuts where the total area is the smallest. `uniform` gives every quad the same height, over the height of the sprite. `grid` puts the quads on the rows of `gridRows`, whatever the sprite: every frame has the same quads on the same rows. `shared` puts the quads of every frame on the same rows too, cut where the quads of all the frames together are the smallest, with the `quads`, `quadShape`, `padding` and `coverNextFrame` of the geometry. On a single sprite, or with `accumulateSprites`, `shared` is `optimal`. |
| `quadShape` | `"rectangle" \| "trapezoid"` | `"rectangle"` | For `stacked-quads`. `rectangle`: the left and right sides of a quad are vertical, and it is as wide as the sprite is at its widest between its top and its bottom. `trapezoid`: the sides lean to follow the sprite. The same 4 vertices, and the quad never leaves the image. |
| `gridRows` | `"content" \| "frame" \| number[]` | `"content"` | For the `grid` split only. The rows of the cell that the quads are on. `"content"`: the rows that at least one frame uses, shared equally. `"frame"`: the whole height. Two numbers `[top, bottom)`, in pixels from the top: these rows, shared equally. More numbers: the cuts themselves. See [`gridRows`](#gridrows). |
| `scale` | `number` | `1` | Only changes the number in `data.areaReduction`, which becomes `1 - (1 - areaReduction) * scale`. The geometry is the same. |

Notes:

- `quads` and `vertices` are rounded down to whole numbers.
- With `optimal`, the cuts are picked among at most 256 evenly spaced rows of the sprite. On a sprite with more than 256 rows of solid pixels, each cut is then moved to the best row near it.
- With `optimal` and `uniform`, a quad without solid pixels is left out. Two rectangles that follow each other with the same left and right sides are returned as one.
- With `grid`, and with `shared` on a flipbook, there are always as many quads as asked for, and a quad without solid pixels has no width.
- The numbers of `gridRows` are rounded down to whole numbers and kept inside the cell. Each row has to be at or after the one before: a row that is before the previous one is taken as the previous one.
- `gridRows` does nothing with the `optimal`, `uniform` and `shared` splits.

### A geometry that cuts nothing

```ts
// every pixel that is not fully transparent is solid, with 1 pixel around them for texture filtering
const geometry = new DietSpriteGeometry(texture, { threshold: 0, padding: 1 });
```

With the default `threshold` of 0.01, a pixel is solid when its alpha is over 0.01 × 255 = 2.55, so from 3. The pixels with an alpha of 1 or 2 are not solid, and the geometry can leave them out. Nobody sees them, but a test that compares the geometry with a full quad, pixel by pixel, finds them.

Measured on `app/assets/cloud.png`, which has 2514 such pixels, with a polygon of 8 vertices:

| Settings | Pixels that are not fully transparent, left out | `areaReduction` |
| --- | ---: | ---: |
| the defaults | 215, all with an alpha of 1 or 2 | 0.238 |
| `{ padding: 1 }` | 84 | 0.225 |
| `{ threshold: 0 }` | 0 | 0.199 |
| `{ threshold: 0, padding: 1 }` | 0 | 0.186 |

- `threshold: 0` is what keeps every pixel. `padding` does not: the faint pixels can be further from the solid ones than the padding.
- `padding: 1` is for the texture filter, which spreads a pixel over its neighbours when the sprite is not drawn pixel for pixel. Without it, `{ threshold: 0 }` still cuts a few pixels of `cloud.png` drawn at twice its size.
- A sprite drawn smaller with mipmaps can need more padding: at most about as many pixels as it is times smaller. Measured on `cloud.png` with `threshold: 0`, against a full quad: 1 pixel is enough down to a quarter of the size, and 4 pixels at an eighth. At a sixteenth, 16 pixels leave no difference, and 4 pixels leave 11 pixels that differ, by 2 out of 255 at most.
- On the command line these are `--threshold 0` and `--padding 1`.

## `getSolidRows`

```ts
declare function getSolidRows(
  img: SpriteImage | Texture,
  settings?: Partial<Pick<Settings, "slices" | "threshold" | "filter" | "alphaColor" | "padding">>
): [number, number] | undefined;
```

The rows `[top, bottom)` of a cell that have solid pixels in at least one frame of the flipbook. `undefined` when no frame has any.

These are the rows of `gridRows: "content"`, the default of the `grid` split, so a geometry does not need this function. [Call it](#finding-the-rows-yourself) when you need the rows themselves, or once for a flipbook that is on a canvas. Given as the `gridRows` of every frame, the result makes the quads of the `grid` split share these rows equally.

```ts
const slices: [number, number] = [16, 16];
const gridRows = getSolidRows(canvas, { slices }); // once for the flipbook

const geometry = new StackedQuadsGeometry(canvas, {
  quads: 6,
  slices,
  indices: [3, 2],
  quadSplit: "grid",
  gridRows,
});
```

| Argument | Type | What it does |
| --- | --- | --- |
| `img` | `SpriteImage \| Texture` | A loaded image, a canvas, an `ImageBitmap`, or a texture that holds one. It throws when there are no pixels to read yet. |
| `settings` | optional | `slices`, `threshold`, `filter`, `alphaColor` and `padding`, as in [`Settings`](#settings), with the same defaults. |

- It reads every frame once. Call it once for a flipbook, not once per frame.
- Pass the same `threshold`, `filter`, `alphaColor` and `padding` as for the geometries. The rows include the padding.
- When it returns `undefined`, `gridRows` is left out, which is `"content"` again.

For `app/assets/impostor.png` cut in 16×16, it returns `[21, 108]`: of the 128 rows of a cell, only rows 21 to 107 are ever used.

## `getSharedCuts`

```ts
declare function getSharedCuts(
  img: SpriteImage | Texture,
  settings?: Partial<
    Pick<
      Settings,
      | "slices"
      | "threshold"
      | "filter"
      | "alphaColor"
      | "padding"
      | "quads"
      | "quadShape"
      | "coverNextFrame"
    >
  >
): number[];
```

The rows where to cut every frame of a flipbook in `quads` stacked quads, so that the quads of all the frames together have the smallest area.

These are the rows of `quadSplit: "shared"`, so a geometry does not need this function. [Call it](#finding-the-rows-yourself) when you need the rows themselves, or once for a flipbook that is on a canvas. Given as the `gridRows` of every frame, with the `grid` split, the result makes the same geometries as `shared`.

It returns `quads + 1` rows: the row where each quad starts, then the row where the last one ends. The first is the first row that has solid pixels in any frame, and the last is one past the last such row.

| Argument | Type | What it does |
| --- | --- | --- |
| `img` | `SpriteImage \| Texture` | A loaded image, a canvas, an `ImageBitmap`, or a texture that holds one. It throws when there are no pixels to read yet. |
| `settings` | optional | `slices`, `threshold`, `filter`, `alphaColor`, `padding`, `quads`, `quadShape` and `coverNextFrame`, as in [`Settings`](#settings), with the same defaults. |

- It reads every frame once. Call it once for a flipbook, not once per frame.
- Pass the same `threshold`, `filter`, `alphaColor` and `padding` as for the geometries. The quads only cover the rows from the first cut to the last, so these have to be the rows that the geometries use.
- Pass the same `quadShape` and `coverNextFrame` too, for the cuts to be the best ones for these geometries.
- `quads` is the number of quads to cut. The geometries then get one quad between each row and the next, and their own `quads` is not used.
- When the frames have fewer rows of solid pixels than `quads`, some rows are returned twice, and the quads between them have no height. When no frame has solid pixels, every row is 0.
- The cuts are picked among at most 256 evenly spaced rows.
- It does more work than `getSolidRows`, mostly with `quadShape: "trapezoid"`. See the [time it takes](measurements.md#time).

For `app/assets/impostor.png` cut in 16×16:

| Call | Returns |
| --- | --- |
| `getSharedCuts(image, { slices, quads: 6 })` | `[21, 36, 49, 63, 81, 95, 108]` |
| `getSharedCuts(image, { slices, quads: 6, quadShape: "trapezoid" })` | `[21, 35, 47, 60, 81, 95, 108]` |
| `getSharedCuts(image, { slices, quads: 4 })` | `[21, 36, 49, 95, 108]` |

The command line has the same cuts with `--split shared`, and writes them in the [`.json` file](json-format.md) as `"cuts"`. `quadSplit: "shared"` cuts on these rows: it calls `getSharedCuts` with the settings of the geometry, `quads`, `quadShape`, `padding` and `coverNextFrame` included.

## Filters

What is measured in a pixel to tell if it is solid. The result goes from 0 to 1 and is compared to `threshold`.

| `filter` | Measures | Use it for |
| --- | --- | --- |
| `"alpha"` | Alpha. | Images with transparency. |
| `"luminance"` | How bright the pixel looks: `0.2126 * red + 0.7152 * green + 0.0722 * blue`. | Sprites on a black background. |
| `"value"` | The average of red, green and blue. | The same, when every channel should count the same. |

`luminance` and `value` do not look at alpha.

`checkPointAlpha`, `checkPointLuminance` and `checkPointValue` are exported and are the strings `"alpha"`, `"luminance"` and `"value"`. They are also available from `diet-sprite/filters`.

`filter` and `alphaColor` are settings of both geometry classes and of the `PolygonGenerator`:

```ts
import { DietSpriteGeometry, StackedQuadsGeometry, checkPointLuminance } from "diet-sprite";

// an explosion on a black background, without an alpha channel
const explosion = new DietSpriteGeometry(texture, { filter: "luminance", threshold: 0.1 });

// the same filter, under the name it had as a function
const same = new DietSpriteGeometry(texture, { filter: checkPointLuminance, threshold: 0.1 });

// a sprite on a magenta background
const keyed = new StackedQuadsGeometry(texture, { alphaColor: [255, 0, 255], threshold: 0.1 });
```

## Types

| Type | |
| --- | --- |
| `Settings` | [Every setting](#settings), each with its default. |
| `Options` | `Partial<Settings>`: the settings that are given. What the `PolygonGenerator` takes. |
| `DietSpriteOptions` | What `DietSpriteGeometry` takes: `Options` without `algorithm`, `quads`, `quadSplit`, `quadShape` and `gridRows`. |
| `StackedQuadsOptions` | What `StackedQuadsGeometry` takes: `Options` without `algorithm`, `vertices` and `stayInside`. |
| `SpriteImage` | `HTMLImageElement \| HTMLCanvasElement \| ImageBitmap \| OffscreenCanvas`: what the pixels of a sprite can be read from. |
| `QuadSplit` | `"optimal" \| "uniform" \| "grid" \| "shared"` |
| `QuadShape` | `"rectangle" \| "trapezoid"` |
| `Filter` | `"alpha" \| "luminance" \| "value"` |
| `Point` | `{ x: number; y: number }`. Nothing in the package takes or returns one. |

## Reading pixels

- The pixels of an image are kept after they are read. Making a geometry again from the same cell of the same image, with another threshold, vertex count or algorithm, does not read the image again. Only the last read of each image is kept.
- The rows of `quadSplit: "shared"`, and of the `grid` split with `gridRows: "content"`, are kept too, for each image and each set of the settings they depend on. Finding them reads every frame of the flipbook, and it is done once.
- Both are kept for an `<img>` that has loaded and for an `ImageBitmap`. Nothing is kept for an `HTMLCanvasElement` or an `OffscreenCanvas`, which can be drawn on between two calls: it is read every time. See [finding the rows yourself](#finding-the-rows-yourself).
- Nothing is kept alive by it: what is kept goes away with its image.
- If the document has a `<canvas id="bvc-image">`, the library draws into it instead of a canvas of its own. It is resized to the size of a cell every time.

## Deprecated

The [positional form](#deprecated-positional-form) of `DietSpriteGeometry` is deprecated and still works. `userData.reduction` is the old name of [`userData.areaReduction`](#what-a-geometry-contains) and still holds the same number.

The two below are marked `@deprecated` in the source and will be removed. **Both are broken: they do not clip a flipbook frame by frame.** Use `DietSpriteGeometry` with `indices`, as in [Flipbooks](#flipbooks), or [bake the flipbook](cli.md) and [load the result](baked-files-in-three.md).

| | |
| --- | --- |
| `createClippedFlipbook(imageOrTexture, vertices, threshold, slices)` | Returns `[geometry, dataTexture, positions, { avg, min, max }]`. It makes every frame with `accumulateSprites`, so every frame gets the same positions: the flipbook is not clipped frame by frame. It throws when no frame gives exactly `vertices` vertices. |
| `new ClippedFlipbookGeometry(vertices)` | A geometry with a `position` attribute of zeros and a `normal` attribute, for `vertices` vertices. It has no `uv` and no index. |
