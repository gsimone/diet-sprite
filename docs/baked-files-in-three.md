# Using baked files in three.js

Geometry baked by the [command line tool](cli.md) does not need the `diet-sprite` package at runtime. A baked file holds plain buffers, and this page shows how to turn them into a `BufferGeometry`.

- [Load a `.json` file](#load-a-json-file)
- [Play a flipbook](#play-a-flipbook)
- [One geometry for every frame](#one-geometry-for-every-frame)
- [Load a `.strips` file](#load-a-strips-file)
- [Play a `.strips` file with one mesh](#play-a-strips-file-with-one-mesh)
- [Blend frames of a `.strips` file](#blend-frames-of-a-strips-file)
- [An octahedral impostor](#an-octahedral-impostor)

## Load a `.json` file

Bake the image:

```bash
diet-sprite bake app/assets/cloud.png --out baked/
```

Serve `baked/cloud.json` with your app, then:

```ts
import { BufferAttribute, BufferGeometry } from "three";

type BakedFrame = {
  index: [number, number];
  areaReduction: number;
  positions: number[];
  uv: number[];
  indices: number[];
};

type Baked = {
  image: string;
  width: number;
  height: number;
  slices: [number, number];
  accumulated: boolean;
  coversNextFrame: boolean;
  padding: number;
  algorithm: "convex-hull" | "stacked-quads";
  quadShape?: "trapezoid";
  gridRows?: [number, number];
  cuts?: number[];
  frames: BakedFrame[];
};

/** The geometry of one frame of a baked .json file. */
export function geometryFromBakedFrame(frame: BakedFrame): BufferGeometry {
  const geometry = new BufferGeometry();
  const normals = new Float32Array(frame.positions.length);

  // every vertex faces +z
  for (let i = 2; i < normals.length; i += 3) normals[i] = 1;

  geometry.setAttribute("position", new BufferAttribute(new Float32Array(frame.positions), 3));
  geometry.setAttribute("uv", new BufferAttribute(new Float32Array(frame.uv), 2));
  geometry.setAttribute("normal", new BufferAttribute(normals, 3));
  geometry.setIndex(frame.indices);
  geometry.userData.areaReduction = frame.areaReduction;

  return geometry;
}

/** The geometries of a baked .json file, one per frame. */
export async function loadBaked(url: string): Promise<BufferGeometry[]> {
  const baked: Baked = await (await fetch(url)).json();

  return baked.frames.map(geometryFromBakedFrame);
}
```

```ts
import { Mesh, MeshBasicMaterial, TextureLoader } from "three";

const texture = await new TextureLoader().loadAsync("cloud.png");
const [geometry] = await loadBaked("baked/cloud.json");

const sprite = new Mesh(geometry, new MeshBasicMaterial({ map: texture, transparent: true }));
```

The result is the same geometry as `new DietSpriteGeometry(texture)` makes in the browser: the same positions, uvs, triangles and `userData.areaReduction`. The fields of the file are described in the [`.json` format](json-format.md).

The uvs expect the default `texture.flipY`, which `TextureLoader` uses.

## Play a flipbook

Bake one geometry per frame:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --out baked/
```

`loadBaked` returns the 256 geometries in the order of the frames: left to right, then top to bottom. The uvs of each geometry already point to the cell of its frame, so the material needs nothing else. Swap the geometry of the mesh to change frame:

```ts
const geometries = await loadBaked("baked/impostor.json");
const flipbook = new Mesh(geometries[0], new MeshBasicMaterial({ map: texture, transparent: true }));

function showFrame(frame: number) {
  flipbook.geometry = geometries[frame % geometries.length];
}
```

If the flipbook blends from a frame to the next, bake with `--cover-next-frame`. The material that samples the two frames is in [blend to the next frame](api.md#blend-to-the-next-frame): it works with baked geometries as it is. A `.strips` file does not need the option: its mesh [covers the frames it blends](#blend-frames-of-a-strips-file) by itself.

The same code loads any shape: polygons, stacked quads, trapezoids. With `--split grid` or `--split shared`, every frame has the same vertices in the same order, so one geometry can be kept and its `position` and `uv` attributes copied from the frame to show.

## One geometry for every frame

With `--accumulate` the file has a single geometry that covers every frame:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --accumulate --out baked/
```

Its uvs point to the top left cell. To show another frame, move the texture by whole cells:

```ts
const [columns, rows] = [16, 16];

function showCell(column: number, row: number) {
  texture.offset.set(column / columns, -row / rows);
}
```

A flipbook material that calculates the uvs of the frame itself can use `position.xy + 0.5` as the uv inside the cell.

## Load a `.strips` file

A [`.strips` file](strips-format.md) stores the same number of stacked quads for every frame, as two numbers per quad, or four when the sides of the quads lean. Bake it:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --format strips --out baked/
```

Read it with `decodeStrips`, the [reference decoder](strips-format.md#reference-decoder) of the format. It reads both versions of the format and gives every strip its four corners, so the function below does not have to tell rectangles from trapezoids. It makes the geometry of one frame:

```ts
import { BufferAttribute, BufferGeometry } from "three";

type Strip = {
  top: number;
  bottom: number;
  leftTop: number;
  rightTop: number;
  leftBottom: number;
  rightBottom: number;
};
type StripsTable = { columns: number; rows: number; frameCount: number; frames: Strip[][] };

/** The geometry of one frame of a decoded .strips file. */
export function geometryFromStrips(table: StripsTable, frame: number): BufferGeometry {
  const { columns, rows, frameCount } = table;

  // a file with a single frame has the same strips for every frame
  const strips = table.frames[frameCount === 1 ? 0 : frame];
  const column = frame % columns;
  const row = Math.floor(frame / columns);

  const positions: number[] = [];
  const uv: number[] = [];
  const indices: number[] = [];

  for (const { top, bottom, leftTop, rightTop, leftBottom, rightBottom } of strips) {
    if (leftTop === rightTop) continue; // an empty strip

    const i = positions.length / 3;

    // top left, top right, bottom left, bottom right
    for (const [x, y] of [[leftTop, top], [rightTop, top], [leftBottom, bottom], [rightBottom, bottom]]) {
      positions.push(x - 0.5, 0.5 - y, 0);
      uv.push((column + x) / columns, 1 - (row + y) / rows);
    }

    indices.push(i, i + 2, i + 3, i, i + 3, i + 1);
  }

  const geometry = new BufferGeometry();
  const normals = new Float32Array(positions.length);

  for (let n = 2; n < normals.length; n += 3) normals[n] = 1;

  geometry.setAttribute("position", new BufferAttribute(new Float32Array(positions), 3));
  geometry.setAttribute("uv", new BufferAttribute(new Float32Array(uv), 2));
  geometry.setAttribute("normal", new BufferAttribute(normals, 3));
  geometry.setIndex(indices);

  return geometry;
}
```

```ts
const table = decodeStrips(await (await fetch("baked/impostor.strips")).arrayBuffer());
const geometry = geometryFromStrips(table, 37);
```

The same two lines load a file baked with `--split shared`, `--quad-shape trapezoid` or both:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --format strips --split shared --quad-shape trapezoid --out baked/
```

This makes one geometry per frame, like the `.json` file does. What a `.strips` file adds is that it is small, and that every frame has the same vertex layout, so one geometry can be kept and its vertices moved in a vertex shader. The next section does that.

## Play a `.strips` file with one mesh

One mesh, one draw call, and nothing to upload when the frame changes: the vertex shader reads the sides of the strips from a texture, and the frames to draw are a uniform. It draws one frame, or up to three frames blended, with quads that cover all of them.

```ts
import {
  BufferAttribute,
  DataTexture,
  FloatType,
  InstancedBufferAttribute,
  InstancedBufferGeometry,
  Mesh,
  RGBAFormat,
  RGFormat,
  ShaderMaterial,
  Sphere,
  Texture,
  UnsignedByteType,
  Vector3,
} from "three";

/** What `decodeStrips` returns, as far as the mesh needs it. */
type DecodedStrips = {
  columns: number;
  rows: number;
  frameCount: number;
  strips: number;
  bits: number;
  frameHeight: number;
  values: number;
  cuts: number[];
  start: number;
  bytes: Uint8Array;
};

/** One mesh that plays a decoded .strips file. `map` is the image of the flipbook. */
export function meshFromStrips(table: DecodedStrips, map: Texture) {
  const { columns, rows, frameCount, strips, bits, frameHeight, values, cuts, start, bytes } = table;

  // the values of the file as a texture: a texel per strip, a row of texels per frame
  const count = frameCount * strips * values;
  const view = new DataView(bytes.buffer, bytes.byteOffset + start);
  const texels =
    bits === 16
      ? Float32Array.from({ length: count }, (_, i) => view.getUint16(i * 2, true) / 65535)
      : bits === 8
        ? bytes.slice(start, start + count) // the bytes of the file, as they are
        : // two values of 4 bits to a byte, the first in its high half. Times 17: 15 becomes 255
          Uint8Array.from({ length: count }, (_, i) => ((bytes[start + (i >> 1)] >> (i % 2 === 0 ? 4 : 0)) & 15) * 17);

  // 2 values are left and right, 4 values are the four corners
  const sides = new DataTexture(
    texels,
    strips,
    frameCount,
    values === 4 ? RGBAFormat : RGFormat,
    bits === 16 ? FloatType : UnsignedByteType
  );
  sides.needsUpdate = true;

  // one quad, drawn once per strip
  const geometry = new InstancedBufferGeometry();
  geometry.instanceCount = strips;

  // (0, 0) is the top left of a strip, (1, 1) its bottom right
  geometry.setAttribute("corner", new BufferAttribute(new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), 2));
  geometry.setIndex([0, 2, 3, 0, 3, 1]);

  // the top and the bottom of each strip, as fractions of the frame: the same for every frame
  const stripRows = new Float32Array(strips * 2);

  for (let i = 0; i < strips; i++) {
    stripRows[i * 2] = cuts[i] / frameHeight;
    stripRows[i * 2 + 1] = cuts[i + 1] / frameHeight;
  }

  geometry.setAttribute("stripRows", new InstancedBufferAttribute(stripRows, 2));

  // there is no position attribute to work the bounds out from: the strips stay in the frame,
  // which goes from -0.5 to 0.5
  geometry.boundingSphere = new Sphere(new Vector3(), Math.SQRT1_2);

  const material = new ShaderMaterial({
    transparent: true,
    uniforms: {
      map: { value: map },
      sides: { value: sides },
      trapezoids: { value: values === 4 },
      views: { value: [0, 0, 0] }, // the frames to cover: three times the same one for a single frame
      weights: { value: [1, 0, 0] }, // how much of each to show
      frames: { value: frameCount },
      slices: { value: [columns, rows] },
    },
    vertexShader: /* glsl */ `
      in vec2 corner;
      in vec2 stripRows;

      uniform highp sampler2D sides;
      uniform bool trapezoids;
      uniform ivec3 views;
      uniform int frames;

      out vec2 vCell;

      // the values of this strip in a frame. A file with a single frame has the same for every frame
      vec4 sidesOf(int frame) {
        return texelFetch(sides, ivec2(gl_InstanceID, frames == 1 ? 0 : frame), 0);
      }

      // the strip that covers two strips. An empty one has its left on its right, and adds nothing
      vec4 cover(vec4 a, vec4 b) {
        if (a.g <= a.r) return b;
        if (b.g <= b.r) return a;

        return vec4(min(a.r, b.r), max(a.g, b.g), min(a.b, b.b), max(a.a, b.a));
      }

      void main() {
        vec4 side = cover(cover(sidesOf(views.x), sidesOf(views.y)), sidesOf(views.z));

        // left and right on the row of this corner: with 4 values, the bottom row has its own
        vec2 leftRight = trapezoids ? mix(side.rg, side.ba, corner.y) : side.rg;

        // fractions of the frame, from its top left
        vCell = vec2(mix(leftRight.x, leftRight.y, corner.x), mix(stripRows.x, stripRows.y, corner.y));
        gl_Position = projectionMatrix * modelViewMatrix * vec4(vCell.x - 0.5, 0.5 - vCell.y, 0.0, 1.0);
      }
    `,
    fragmentShader: /* glsl */ `
      uniform sampler2D map;
      uniform ivec3 views;
      uniform vec3 weights;
      uniform ivec2 slices;

      in vec2 vCell;

      // the pixel of a frame at this place of the frame, with its color times its alpha
      vec4 view(int frame) {
        vec2 cell = vec2(frame % slices.x, frame / slices.x);
        vec4 color = texture(map, vec2((cell.x + vCell.x) / float(slices.x), 1.0 - (cell.y + vCell.y) / float(slices.y)));

        return vec4(color.rgb * color.a, color.a);
      }

      void main() {
        vec4 color = view(views.x) * weights.x + view(views.y) * weights.y + view(views.z) * weights.z;

        gl_FragColor = vec4(color.rgb / max(color.a, 1e-4), color.a);
        #include <colorspace_fragment>
      }
    `,
  });

  return new Mesh(geometry, material);
}
```

```ts
const texture = await new TextureLoader().loadAsync("impostor.png");
const table = decodeStrips(await (await fetch("baked/impostor.strips")).arrayBuffer());

const flipbook = meshFromStrips(table, texture);
scene.add(flipbook);

const { views, weights } = flipbook.material.uniforms;
const count = table.columns * table.rows;

/** Shows one frame. */
function showFrame(frame: number) {
  const f = frame % count;

  views.value = [f, f, f];
  weights.value = [1, 0, 0];
}
```

- **Any `.strips` file plays with this code.** Both versions of the format, 4, 8 and 16 bits, rectangles and trapezoids: `decodeStrips` reads the header, and the function picks the texture from it.
- **The shaders are [the ones of the format page](strips-format.md#in-a-vertex-shader)**, with the matrices of three.js. A `ShaderMaterial` adds the `#version` line and the precisions itself.
- **It needs WebGL 2**, for `texelFetch` and `gl_InstanceID`. three.js uses it when the browser has it, and always from r163.
- **`#include <colorspace_fragment>`** converts the color for the screen, as `MeshBasicMaterial` does. Before r154 of three.js its name is `<encodings_fragment>`.
- **`boundingSphere` is set by hand.** The positions are made in the shader, so three.js has nothing to work the bounds out from. Without the sphere it finds an empty one and never draws the mesh. With it, the mesh is culled when it leaves the view, like any other. Raycasting does not find this mesh.
- **A `DataTexture` is right as it is made**: no filtering, no mipmaps, no flip, and rows of any number of bytes. With 16 bits it is a float texture, which `texelFetch` reads without an extension.
- An empty strip has no width and draws nothing.
- **A pixel without alpha is drawn black, without alpha.** The fragment shader multiplies the colors by their alpha to blend them, so the color that the image has under its transparent pixels is not kept. It shows no difference with the usual blending.

## Blend frames of a `.strips` file

The mesh above draws up to three frames at once. Its vertex shader merges their strips, so the quads cover every frame that is drawn: see [cover several frames](strips-format.md#cover-several-frames). The file is baked as usual, without `--cover-next-frame`.

To blend from a frame to the next:

```ts
/** Shows a time in frames: 3.25 is a quarter of the way from frame 3 to frame 4. */
function showTime(time: number) {
  const frame = Math.floor(time) % count;
  const next = (frame + 1) % count;
  const blend = time % 1;

  views.value = [frame, next, next];
  weights.value = [1 - blend, blend, 0];
}
```

The vertices move when `frame` changes, and stay where they are during the blend.

## An octahedral impostor

An octahedral impostor is a flipbook of views of an object, from directions all around it. It is drawn as a quad that faces the camera and shows the three views nearest to the direction of the camera, blended. `impostor.png` is one, of 16×16 views.

This function picks the three views and their weights:

```ts
import { Vector3 } from "three";

/**
 * The three views of an octahedral impostor around a direction, and how much to show of each.
 *
 * @param direction from the object to the camera, in the space of the object. Of any length
 * @param size the views on a side of the flipbook: 16 for 16x16
 */
export function viewsOfImpostor(direction: Vector3, size: number) {
  const { x, y, z } = direction;
  const sum = Math.abs(x) + Math.abs(y) + Math.abs(z);

  // the direction on an octahedron, unfolded on a square from -1 to 1: the front half is the
  // diamond in the middle, and the back half is folded out to the corners
  let u = x / sum;
  let v = y / sum;

  if (z < 0) {
    [u, v] = [(1 - Math.abs(v)) * (u < 0 ? -1 : 1), (1 - Math.abs(u)) * (v < 0 ? -1 : 1)];
  }

  // in views, from the top left one: the first row looks from above
  const column = (u * 0.5 + 0.5) * (size - 1);
  const row = (0.5 - v * 0.5) * (size - 1);
  const c = Math.min(Math.floor(column), size - 2);
  const r = Math.min(Math.floor(row), size - 2);
  const right = column - c;
  const down = row - r;

  // the square of four views around the direction is cut in two triangles along its diagonal
  const first = r * size + c;
  const second = right > down ? first + 1 : first + size;
  const third = first + size + 1;

  return {
    views: [first, second, third],
    weights: [1 - Math.max(right, down), Math.abs(right - down), Math.min(right, down)],
  };
}
```

```ts
import { Camera, Vector3 } from "three";

const impostor = meshFromStrips(table, texture);
const direction = new Vector3();

// before every render
function update(camera: Camera) {
  // the quad faces the camera
  impostor.quaternion.copy(camera.quaternion);

  direction.copy(camera.position).sub(impostor.position);
  const { views, weights } = viewsOfImpostor(direction, table.columns);

  impostor.material.uniforms.views.value = views;
  impostor.material.uniforms.weights.value = weights;
}
```

- **The layout it expects**: the views are on the corners of the cells of a square, so the first and the last view of a row are on its borders. The view in the middle looks from `+z`, the views on the left border from `-x` and the views on the top border from `+y`. The four corners are the same view, from `-z`. `impostor.png` is laid out like this. Another image may flip an axis or put its views in the middle of the cells: change the lines that work out `column` and `row`.
- **The object does not turn.** `direction` is in the space of the object as it was when its views were made. To turn the impostor, turn `direction` the other way.
- **The three views are drawn over each other as they are in the image.** That is what lets their strips merge. It is the simplest impostor: it has no parallax, and the blend shows as a ghost where a view differs much from the ones next to it. In `impostor.png` that is around the views from straight above and straight below, where each view is turned from its neighbours.
- **What the merge costs** is in [cover several frames](strips-format.md#cover-several-frames): on `impostor.png`, three merged views draw 1.67 pixels for each solid pixel, where a full quad draws 7.57.
