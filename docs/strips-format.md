# The `.strips` file format

A `.strips` file is a table of stacked quads for the frames of a flipbook. It is written by `diet-sprite bake --format strips` and is meant to be read by your own code: a loader, or a vertex shader.

Every frame has the same number of **strips**, on the same rows. A strip is a quad that covers a fixed range of rows of the frame. Only its left and right sides change from a frame to the next, so the file stores two numbers per strip per frame, or four when the sides lean.

![Four frames of a flipbook, each with four strips on the same rows, with sides that lean](images/strips-trapezoids.png)

*Four frames baked with `--format strips --quads 4 --split shared --quad-shape trapezoid`, drawn by `--preview`. The four strips are cut on the same rows in every frame.*

- [Two versions](#two-versions)
- [Layout of version 1, `DSQ1`](#layout-of-version-1-dsq1)
- [Layout of version 2, `DSQ2`](#layout-of-version-2-dsq2)
- [Frames](#frames)
- [The rows of a strip](#the-rows-of-a-strip)
- [The sides of a strip](#the-sides-of-a-strip)
- [4, 8 or 16 bits](#4-8-or-16-bits)
- [A worked example](#a-worked-example)
- [Reference decoder](#reference-decoder)
- [From a strip to a quad](#from-a-strip-to-a-quad)
- [In a vertex shader](#in-a-vertex-shader)
- [Cover several frames](#cover-several-frames)
- [What the file does not store](#what-the-file-does-not-store)

## Two versions

The first four bytes of the file say which version it is. **A reader has to know both**: the tool writes version 1 whenever it can hold the quads, and version 2 otherwise.

| | Version 1, `DSQ1` | Version 2, `DSQ2` |
| --- | --- | --- |
| Written for | `--format strips` on its own, which is `--split grid` with rectangles | `--split shared`, `--quad-shape trapezoid`, or both |
| The rows of the strips | Equal heights, worked out from `top` and `height` | Any rows, written in the file as `cuts` |
| Numbers per strip | 2: left, right | 2: left, right. Or 4: left and right on the top row, then on the bottom row |
| Size, for 256 frames of 8 strips of 8 bits | 4116 bytes | 4132 bytes with 2 numbers, 8228 bytes with 4 |

A file that was `DSQ1` before `DSQ2` existed is still written byte for byte the same.

All numbers are unsigned and little endian. There is no padding and no alignment.

## Layout of version 1, `DSQ1`

| Offset | Size | Type | Field | Meaning |
| --- | --- | --- | --- | --- |
| 0 | 4 | bytes | magic | The ASCII characters `DSQ1`: `44 53 51 31`. |
| 4 | 2 | u16 | `columns` | The cells of the flipbook, horizontally. |
| 6 | 2 | u16 | `rows` | The cells of the flipbook, vertically. |
| 8 | 2 | u16 | `frames` | The frames stored in the file. `columns * rows`, or 1 for a file baked with `--accumulate`. |
| 10 | 2 | u16 | `strips` | The strips of each frame. At least 1. |
| 12 | 2 | u16 | `bits` | The size of a number of a strip: 4, 8 or 16. |
| 14 | 2 | u16 | `frameHeight` | The height of a frame, in pixels. |
| 16 | 2 | u16 | `top` | The row of the frame where the first strip starts, in pixels from the top. |
| 18 | 2 | u16 | `height` | The number of rows that the strips share between them, in pixels. |
| 20 | `frames * strips * 2 * bits / 8` | 4 bits, u8 or u16 | values | `left`, then `right`, for every strip of every frame. |

The header is 20 bytes. The size of the file is exactly `20 + frames * strips * 2 * bits / 8` bytes.

The values of strip `s` of frame `f` start at byte `20 + (f * strips + s) * 2 * bits / 8`.

## Layout of version 2, `DSQ2`

The first six numbers are where they are in version 1.

| Offset | Size | Type | Field | Meaning |
| --- | --- | --- | --- | --- |
| 0 | 4 | bytes | magic | The ASCII characters `DSQ2`: `44 53 51 32`. |
| 4 | 2 | u16 | `columns` | As in version 1. |
| 6 | 2 | u16 | `rows` | As in version 1. |
| 8 | 2 | u16 | `frames` | As in version 1. |
| 10 | 2 | u16 | `strips` | As in version 1. |
| 12 | 2 | u16 | `bits` | As in version 1. |
| 14 | 2 | u16 | `frameHeight` | As in version 1. |
| 16 | 2 | u16 | `values` | The numbers of a strip. 2: `left`, `right`. 4: `leftTop`, `rightTop`, `leftBottom`, `rightBottom`. |
| 18 | `(strips + 1) * 2` | u16 | `cuts` | The row of the frame where each strip starts, then the row where the last one ends, in pixels from the top. They never go down. |
| `20 + 2 * strips` | `frames * strips * values * bits / 8` | 4 bits, u8 or u16 | values | The numbers of every strip of every frame. |

The size of the file is exactly `20 + 2 * strips + frames * strips * values * bits / 8` bytes.

The values of strip `s` of frame `f` start at byte `20 + 2 * strips + (f * strips + s) * values * bits / 8`.

A reader should refuse a file with another magic, another value of `bits` or `values`, another size, `cuts` that go down or end past `frameHeight`, or, in version 1, `top + height` over `frameHeight`.

## Frames

Frames go left to right, then top to bottom: frame `f` is in column `f % columns` and row `floor(f / columns)` of the flipbook, counted from the top left.

A file baked with `--accumulate` has `frames = 1`. Its strips cover every frame of the flipbook, so the same strips are used whatever the frame. `columns` and `rows` still describe the flipbook.

A file baked with `--cover-next-frame` has the usual number of frames. The strips of a frame cover that frame and the one after it.

## The rows of a strip

Strip `i` covers the rows from `cuts[i]` to `cuts[i + 1]`, the second not included. Rows are counted from the top of the frame, starting at 0. Divide by `frameHeight` to get a fraction of the frame.

**In version 2**, `cuts` is in the file. The strips do not have to be as tall as each other. With `--split shared`, the cuts are where the frames together have the smallest area. Two cuts can be the same row: that strip has no rows, and is empty in every frame.

**In version 1**, the strips share the rows from `top` to `top + height` equally, and `cuts` is worked out:

```
cuts[i] = top + floor((2 * i * height + strips) / (2 * strips))
```

This is `top + i * height / strips` rounded to the nearest whole row, halves rounded up. Strips are whole rows of pixels. When `height` is not a multiple of `strips`, some strips are one row taller than others. When `strips` is larger than `height`, some strips have no rows.

The rows before the first cut and after the last one have no solid pixels in any frame, unless the file was baked with `--grid-rows frame`. Then the strips cover the whole frame.

## The sides of a strip

The numbers of a strip are fractions of the width of the frame, from the left:

```
fraction = value / (2^bits - 1)
```

So 0 is the left side of the frame, and 15 (with 4 bits), 255 (with 8 bits) or 65535 (with 16 bits) is the right side.

**With 2 values**, the strip is a rectangle from `left` to `right`.

**With 4 values**, the strip is a trapezoid. Its left side goes straight from `leftTop` on the row `cuts[i]` to `leftBottom` on the row `cuts[i + 1]`, and its right side from `rightTop` to `rightBottom`. The four numbers are the corners of the quad in the order top left, top right, bottom left, bottom right.

The values are rounded outwards, so that the strip covers its solid pixels entirely. With `x` where a side is, in pixels from the left of the frame, and `width` the width of a frame in pixels:

```
left  = floor(x * (2^bits - 1) / width)
right = ceil(x * (2^bits - 1) / width)
```

For a rectangle, `x` is a whole number: the first solid column of the strip for `left`, and one past the last solid column for `right`, over all the rows of the strip, after the padding was added. For a trapezoid, `x` is usually not a whole number.

**A strip without solid pixels has all its values at 0.** A strip with solid pixels always has `right > left`, on its top row and on its bottom row. So `left == right` on the top row is the test for an empty strip, in both versions. An empty strip has no area: skip it, or draw it as a quad without width.

## 4, 8 or 16 bits

| `bits` | A number takes | The sides are |
| --- | --- | --- |
| 4 | Half a byte | Rounded outwards by less than 1/15 of the width of the frame. For a frame of 128 pixels, up to 8.5 pixels on each side. |
| 8 | 1 byte | Rounded outwards by less than 1/255 of the width of the frame. For a frame of 128 pixels, up to half a pixel on each side. |
| 16 | 2 bytes, little endian | Rounded outwards by less than 1/65535 of the width of the frame. |

**Values of 4 bits go two to a byte, the first in the high half.** A strip of 2 values is one byte: `0x3c` is `left` 3 and `right` 12. A strip of 4 values is two bytes: `leftTop` and `rightTop`, then `leftBottom` and `rightBottom`. A strip always has an even number of values, so no byte is shared between two strips.

Fewer bits make a smaller file that draws more empty pixels. The file is for 256 frames of 8 strips, and the overdraw is the pixels drawn for each solid pixel, on `app/assets/impostor.png`, where the full quad draws 7.57:

| | 4 bits | 8 bits | 16 bits |
| --- | --- | --- | --- |
| Bytes, with 2 values | 2068 | 4116 | 8212 |
| Overdraw, `--format strips` | 1.72 | 1.45 | 1.43 |
| Overdraw, with `--split shared` | 1.66 | 1.39 | 1.37 |
| Bytes, with 4 values | 4132 | 8228 | 16420 |
| Overdraw, with `--quad-shape trapezoid` | 1.57 | 1.31 | 1.29 |
| Overdraw, with `--split shared --quad-shape trapezoid` | 1.54 | 1.28 | 1.26 |

- **8 bits is the default.** At this size of frame it is within 0.02 of the exact sides.
- **4 bits is for when the table has to be as small as it can be**: 8 strips of a frame fit in 8 bytes, which is two 32-bit integers.
- **At the same size, rectangles of 8 bits draw less than trapezoids of 4 bits**: 1.39 against 1.54, for 4132 bytes both.

With 16 bits, 2 values and a frame at most 65535 pixels wide, the pixel columns can be found back exactly from the width of the frame:

```
first    = ceil(left * width / 65535)
last + 1 = floor(right * width / 65535)
```

## A worked example

A flipbook of 2×1 frames of 8×8 pixels. The first frame has a triangle: row 1 is solid at column 6 only, and each row below starts one column further left, down to row 6, which is solid from column 1 to column 6. The second frame is empty.

```
........ ........
......#. ........
.....##. ........
....###. ........
...####. ........
..#####. ........
.######. ........
........ ........
```

### As version 1

Baked with `--slices 2x1 --format strips --quads 2`, the file is 28 bytes:

```
00000000: 4453 5131 0200 0100 0200 0200 0800 0800  DSQ1............
00000010: 0100 0600 7fe0 1fe0 0000 0000            ............
```

| Bytes | Field | Value |
| --- | --- | --- |
| `44 53 51 31` | magic | `DSQ1` |
| `02 00` | `columns` | 2 |
| `01 00` | `rows` | 1 |
| `02 00` | `frames` | 2 |
| `02 00` | `strips` | 2 |
| `08 00` | `bits` | 8 |
| `08 00` | `frameHeight` | 8 |
| `01 00` | `top` | 1 |
| `06 00` | `height` | 6 |
| `7f e0` | frame 0, strip 0 | `left` 127, `right` 224 |
| `1f e0` | frame 0, strip 1 | `left` 31, `right` 224 |
| `00 00` | frame 1, strip 0 | empty |
| `00 00` | frame 1, strip 1 | empty |

- Rows 1 to 6 have solid pixels, so `top` is 1 and `height` is 6. The cuts are 1, 4 and 7: strip 0 is rows 1 to 3 and strip 1 is rows 4 to 6.
- The solid pixels of strip 0 start at column 4: `left = floor(4 * 255 / 8) = floor(127.5) = 127`.
- They end at column 6: `right = ceil(7 * 255 / 8) = ceil(223.125) = 224`.
- The solid pixels of strip 1 start at column 1: `left = floor(1 * 255 / 8) = floor(31.875) = 31`.
- As fractions, strip 0 goes from 127/255 = 0.498 to 224/255 = 0.878 of the width. The pixels go from 4/8 = 0.5 to 7/8 = 0.875.

### As version 2

Baked with `--slices 2x1 --format strips --quads 2 --quad-shape trapezoid`, the file is 40 bytes:

```
00000000: 4453 5132 0200 0100 0200 0200 0800 0800  DSQ2............
00000010: 0400 0100 0400 0700 bfe0 5fe0 5fe0 00e0  .........._._...
00000020: 0000 0000 0000 0000                      ........
```

| Bytes | Field | Value |
| --- | --- | --- |
| `44 53 51 32` | magic | `DSQ2` |
| `02 00` `01 00` `02 00` `02 00` `08 00` `08 00` | `columns`, `rows`, `frames`, `strips`, `bits`, `frameHeight` | 2, 1, 2, 2, 8, 8 |
| `04 00` | `values` | 4 |
| `01 00` `04 00` `07 00` | `cuts` | 1, 4, 7 |
| `bf e0 5f e0` | frame 0, strip 0 | `leftTop` 191, `rightTop` 224, `leftBottom` 95, `rightBottom` 224 |
| `5f e0 00 e0` | frame 0, strip 1 | `leftTop` 95, `rightTop` 224, `leftBottom` 0, `rightBottom` 224 |
| `00 00 00 00` | frame 1, strip 0 | empty |
| `00 00 00 00` | frame 1, strip 1 | empty |

- The cuts are the same rows as in version 1. Here they are in the file.
- The left side of strip 0 leans along the triangle: it is at column 6 on row 1 and at column 3 on row 4. `leftTop = floor(6 * 255 / 8) = 191` and `leftBottom = floor(3 * 255 / 8) = 95`.
- Strip 1 goes on from there: from column 3 on row 4 to column 0 on row 7.
- The right side is vertical, at column 7 on every row: 224.
- The triangle has 21 solid pixels. The two trapezoids cover 24.2 of the 64 pixels of the frame, and the two rectangles of version 1 cover 27.3.

## Reference decoder

JavaScript, without dependencies. It reads both versions and returns the header and, for every strip of every frame, its rows and its four corners as fractions of the frame. It also returns the file as it is, in `bytes`, and where its values start, in `start`, for code that gives the values to a shader.

```js
/**
 * Reads a .strips file of either version.
 *
 * @param {ArrayBuffer | Uint8Array} bytes the contents of the file
 */
export function decodeStrips(bytes) {
  const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const u16 = (offset) => view.getUint16(offset, true); // little endian

  const magic = data.length >= 20 ? String.fromCharCode(...data.subarray(0, 4)) : "";
  const version = magic === "DSQ1" ? 1 : magic === "DSQ2" ? 2 : 0;

  if (version === 0) {
    throw new Error("not a strips file");
  }

  const columns = u16(4);
  const rows = u16(6);
  const frameCount = u16(8);
  const strips = u16(10);
  const bits = u16(12);
  const frameHeight = u16(14);

  if (bits !== 4 && bits !== 8 && bits !== 16) {
    throw new Error(`values of ${bits} bits are not supported`);
  }

  let values = 2; // the numbers of a strip
  let start = 20; // where the numbers of the strips start
  let cuts; // the row where each strip starts, then the row where the last one ends

  if (version === 1) {
    const top = u16(16);
    const height = u16(18);
    const count = Math.max(strips, 1);

    if (top + height > frameHeight) {
      throw new Error("the strips go past the bottom of the frame");
    }

    // strips of the same height, to the nearest whole row, halves up
    cuts = Array.from(
      { length: strips + 1 },
      (_, i) => top + Math.floor((2 * i * height + count) / (2 * count))
    );
  } else {
    values = u16(16);
    start = 20 + 2 * strips;

    if (values !== 2 && values !== 4) {
      throw new Error(`strips of ${values} values are not supported`);
    }
    if (strips === 0 || data.length < start) {
      throw new Error("the file doesn't have the rows where its strips are cut");
    }

    cuts = Array.from({ length: strips + 1 }, (_, i) => u16(18 + 2 * i));

    if (cuts.some((row, i) => i > 0 && row < cuts[i - 1]) || cuts[strips] > frameHeight) {
      throw new Error("the rows where the strips are cut are not rows of the frame");
    }
  }

  if (data.length !== start + (frameCount * strips * values * bits) / 8) {
    throw new Error(`the file doesn't have ${values} values for every strip of every frame`);
  }

  const max = 2 ** bits - 1;
  const number = (n) => {
    if (bits === 16) return u16(start + n * 2);
    if (bits === 8) return data[start + n];

    // values of 4 bits go two to a byte, the first in the high half
    return (data[start + (n >> 1)] >> (n % 2 === 0 ? 4 : 0)) & 15;
  };
  const value = (n) => number(n) / max;

  const frames = [];

  for (let f = 0; f < frameCount; f++) {
    const frame = [];

    for (let s = 0; s < strips; s++) {
      const n = (f * strips + s) * values;
      const leftTop = value(n);
      const rightTop = value(n + 1);

      frame.push({
        top: cuts[s] / frameHeight, // fractions of the height of the frame, from the top
        bottom: cuts[s + 1] / frameHeight,
        leftTop, // fractions of its width, from the left
        rightTop,
        // a rectangle has the same left and right on its bottom row
        leftBottom: values === 4 ? value(n + 2) : leftTop,
        rightBottom: values === 4 ? value(n + 3) : rightTop,
      });
    }

    frames.push(frame);
  }

  return {
    version,
    columns,
    rows,
    frameCount,
    strips,
    bits,
    frameHeight,
    values,
    cuts,
    top: cuts[0],
    height: cuts[strips] - cuts[0],
    frames,
    start, // the byte where the values start
    bytes: data, // the file, as a Uint8Array
  };
}
```

In Node:

```js
import { readFileSync } from "node:fs";

const table = decodeStrips(readFileSync("baked/impostor.strips"));

console.log(table.version, table.frameCount, table.strips); // 1 256 8
console.log(table.frames[0][1]);
// { top: 0.25, bottom: 0.3359375, leftTop: 0.490…, rightTop: 0.784…, leftBottom: 0.490…, rightBottom: 0.784… }
```

In a browser:

```js
const table = decodeStrips(await (await fetch("impostor.strips")).arrayBuffer());
```

`diet-sprite inspect file.strips` prints the same header, the same `cuts` and the same values, to check a decoder against. It prints 2 numbers per strip for a file with 2 values, where this decoder always returns the four corners. It does not print `start` and `bytes`.

## From a strip to a quad

A strip is the quad with these corners, in this order: top left, top right, bottom left, bottom right.

```
(leftTop, top)   (rightTop, top)   (leftBottom, bottom)   (rightBottom, bottom)
```

All six numbers are fractions of the frame. Positions go from -0.5 to 0.5 over the frame with `y` pointing up, as in the [`.json` files](json-format.md) and in the library. The uvs are in the whole image with `v` pointing up, for the frame in `column` and `row` of the flipbook.

```
x = fraction - 0.5                  for the lefts and rights
y = 0.5 - fraction                  for top and bottom
u = (column + fraction) / columns   for the lefts and rights
v = 1 - (row + fraction) / rows     for top and bottom
```

The two triangles are top left, bottom left, bottom right, then top left, bottom right, top right.

For a file with `frames = 1`, use the strips of frame 0 for every frame, with the `column` and `row` of the frame that is drawn.

The uv of a vertex only depends on its position, so a trapezoid shows the same part of the texture as a rectangle would there. The sides lean, the image does not.

## In a vertex shader

Draw `strips` instances of a quad whose corners are `(0, 0)`, `(1, 0)`, `(0, 1)` and `(1, 1)`. The shader below reads both versions. It needs two things from the file.

**The values, in a texture** that is `strips` texels wide and `frames` texels high, with nearest filtering:

| The file has | Texture | Channels |
| --- | --- | --- |
| 2 values of 8 bits | `RG8` | `r` = left, `g` = right |
| 4 values of 8 bits | `RGBA8` | `r` = leftTop, `g` = rightTop, `b` = leftBottom, `a` = rightBottom |
| 16 bits | A float texture, filled with `value / 65535` | The same channels |
| 4 bits | `RG8` or `RGBA8`, filled with `value * 17` | The same channels |

With 8 bits, the bytes of the file from where the values start are that texture as they are. With 4 bits, `value * 17` is the same fraction as a byte: 15 becomes 255. The values start at byte 20 in version 1, and at byte `20 + 2 * strips` in version 2: the `start` that the [decoder](#reference-decoder) returns.

**The rows of each strip, as an instanced attribute**: `cuts[i] / frameHeight` and `cuts[i + 1] / frameHeight` for instance `i`. They are the same for every frame, so they are set once. This is what makes unequal cuts cost nothing: the shader does not work the rows out, it is given them. For version 1, work `cuts` out as in [the rows of a strip](#the-rows-of-a-strip), or take the `top` and `bottom` that the [decoder](#reference-decoder) returns.

These shaders are GLSL ES 3.00. They are the mapping above and nothing else. For three.js, the same shaders are in a material, with the texture and the attribute made from a decoded file, in [play a `.strips` file with one mesh](baked-files-in-three.md#play-a-strips-file-with-one-mesh).

The vertex shader:

```glsl
#version 300 es
precision highp float;
precision highp int;

in vec2 corner; // (0, 0) is the top left of the strip, (1, 1) its bottom right
in vec2 stripRows; // per instance: the top and the bottom of the strip, as fractions of the frame

uniform highp sampler2D sides; // strips x frames texels: left and right, or the four corners
uniform bool trapezoids; // true for a file with 4 values
uniform ivec3 views; // the frames to cover: three times the same one to draw a single frame
uniform int frames; // from the header
uniform mat4 modelViewProjection;

out vec2 vCell; // where the vertex is in the frame: fractions, from its top left

// The values of this strip in a frame. A file with a single frame has the same for every frame
vec4 sidesOf(int frame) {
  return texelFetch(sides, ivec2(gl_InstanceID, frames == 1 ? 0 : frame), 0);
}

// The strip that covers two strips. An empty one has its left on its right, and adds nothing
vec4 cover(vec4 a, vec4 b) {
  if (a.g <= a.r) return b;
  if (b.g <= b.r) return a;

  return vec4(min(a.r, b.r), max(a.g, b.g), min(a.b, b.b), max(a.a, b.a));
}

void main() {
  vec4 side = cover(cover(sidesOf(views.x), sidesOf(views.y)), sidesOf(views.z));

  // left and right on the row of this corner: with 4 values, the bottom row has its own
  vec2 leftRight = trapezoids ? mix(side.rg, side.ba, corner.y) : side.rg;

  vCell = vec2(mix(leftRight.x, leftRight.y, corner.x), mix(stripRows.x, stripRows.y, corner.y));
  gl_Position = modelViewProjection * vec4(vCell.x - 0.5, 0.5 - vCell.y, 0.0, 1.0);
}
```

The fragment shader:

```glsl
#version 300 es
precision highp float;
precision highp int;

uniform sampler2D map; // the image of the flipbook
uniform ivec3 views; // the same frames as in the vertex shader
uniform vec3 weights; // how much of each to show: they add up to 1
uniform ivec2 slices; // columns, rows

in vec2 vCell;

out vec4 color;

// The pixel of a frame at this place of the frame, with its color times its alpha
vec4 view(int frame) {
  vec2 cell = vec2(frame % slices.x, frame / slices.x);
  vec4 pixel = texture(map, vec2((cell.x + vCell.x) / float(slices.x), 1.0 - (cell.y + vCell.y) / float(slices.y)));

  return vec4(pixel.rgb * pixel.a, pixel.a);
}

void main() {
  vec4 sum = view(views.x) * weights.x + view(views.y) * weights.y + view(views.z) * weights.z;

  color = vec4(sum.rgb / max(sum.a, 1e-4), sum.a);
}
```

- **To draw one frame**, `views` is that frame three times and `weights` is `(1, 0, 0)`.
- **The colors are blended times their alpha**, then divided by the alpha of the result. Without this, a pixel that is solid in one frame and empty in another gets darker, and the sprite has a dark fringe during the blend. For a single frame it changes nothing.
- An empty strip has all its values at 0, so its quad has no width and draws nothing.
- With 2 values, upload the texture as `RG8`. The `b` and `a` channels are then not read.
- `sides` is declared `highp`. In a vertex shader a sampler is `lowp` unless it says otherwise, which is not enough for values of 16 bits on every GPU.
- Both shaders say `precision highp int`: a uniform that two shaders share has to have the same precision in both.

## Cover several frames

A flipbook that blends from a frame to the next draws two frames at once, and an octahedral impostor draws the three views around the direction it is seen from. The quads then have to cover every frame that is drawn.

**The strips of several frames merge with a `min` and a `max`**, because they are on the same rows: the strip that covers two strips goes from the leftmost left to the rightmost right. This is what `cover` does in the vertex shader above, for up to three frames. With 4 values it takes the `min` and the `max` of each corner, which covers both trapezoids.

| To draw | `views` | `weights` |
| --- | --- | --- |
| Frame `f` | `(f, f, f)` | `(1, 0, 0)` |
| Frame `f` blended to frame `g` by `t`, from 0 to 1 | `(f, g, g)` | `(1 - t, t, 0)` |
| Three views `a`, `b` and `c` of an impostor | `(a, b, c)` | Their weights, which add up to 1 |

- **The file is baked as usual**: nothing has to be known about the blend when baking. One file plays without a blend, with a blend to the next frame, and as an impostor.
- **The vertices move only when a frame of `views` changes**, not during the blend.
- **Every frame is sampled at the same place of its own cell**: `vCell` is shared. Strips can only be merged like this when the frames are drawn over each other as they are in the image. An impostor that projects each view on its own plane moves the views apart, and its merged strips no longer cover them.
- **An empty strip is left out of the merge.** Its values are 0, which would otherwise pull the left side of the merged strip to the border of the frame.
- **`--cover-next-frame` does the same when baking**, for the frame and the one after it. It is what a `.json` file needs, which has no shader to merge in. A `.strips` file baked with it does not need `views` to hold the next frame, and cannot give back the strips of a single frame.

What the merge costs, in overdraw on the two flipbooks of 16×16 frames of `app/assets`, for 8 strips of 8 bits. The three frames are the ones an impostor blends: three corners of a square of four frames that are next to each other, for every such square.

| | Full quad | One frame | Three frames merged |
| --- | --- | --- | --- |
| `impostor.png`, `--format strips` | 7.57 | 1.45 | 1.77 |
| `impostor.png`, with `--split shared --quad-shape trapezoid` | 7.57 | 1.28 | 1.67 |
| `depth_1.png`, `--format strips` | 3.39 | 1.29 | 1.42 |
| `depth_1.png`, with `--split shared --quad-shape trapezoid` | 3.39 | 1.12 | 1.28 |

## What the file does not store

- The width of a frame in pixels, and the size of the image. The sides are fractions, so they are not needed to draw.
- The settings it was baked with: threshold, filter, padding, `--cover-next-frame`.
- The area saved. `diet-sprite inspect` calculates it from the table.

Every number of the header is 16 bits, and so is every cut. A flipbook with more than 65535 frames, or frames more than 65535 pixels high, does not fit: `diet-sprite bake` refuses it for that image, and bakes the others.
