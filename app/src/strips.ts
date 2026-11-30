/**
 * Reads and draws `.strips` files, as baked by `diet-sprite bake --format strips`.
 *
 * This is the code of the docs, kept the same: `decodeStrips` is the reference decoder of
 * docs/strips-format.md, and `meshFromStrips` and `viewsOfImpostor` are in
 * docs/baked-files-in-three.md. The one difference is the name of the include that converts
 * the color, which is `encodings_fragment` in the three.js of this app.
 */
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

/** A strip of a frame: its rows and its four corners, as fractions of the frame. */
export type Strip = {
  top: number;
  bottom: number;
  leftTop: number;
  rightTop: number;
  leftBottom: number;
  rightBottom: number;
};

export type DecodedStrips = {
  version: number;
  columns: number;
  rows: number;
  frameCount: number;
  strips: number;
  bits: number;
  frameHeight: number;
  values: number;
  cuts: number[];
  frames: Strip[][];
  /** The byte where the values start */
  start: number;
  /** The file */
  bytes: Uint8Array;
};

/** Reads a .strips file of either version. */
export function decodeStrips(bytes: ArrayBuffer | Uint8Array): DecodedStrips {
  const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const u16 = (offset: number) => view.getUint16(offset, true); // little endian

  const magic =
    data.length >= 20 ? String.fromCharCode(...data.subarray(0, 4)) : "";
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
  let cuts: number[]; // the row where each strip starts, then the row where the last one ends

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
      throw new Error(
        "the file doesn't have the rows where its strips are cut"
      );
    }

    cuts = Array.from({ length: strips + 1 }, (_, i) => u16(18 + 2 * i));

    if (
      cuts.some((row, i) => i > 0 && row < cuts[i - 1]) ||
      cuts[strips] > frameHeight
    ) {
      throw new Error(
        "the rows where the strips are cut are not rows of the frame"
      );
    }
  }

  if (data.length !== start + (frameCount * strips * values * bits) / 8) {
    throw new Error(
      `the file doesn't have ${values} values for every strip of every frame`
    );
  }

  const max = 2 ** bits - 1;
  const number = (n: number) => {
    if (bits === 16) return u16(start + n * 2);
    if (bits === 8) return data[start + n];

    // values of 4 bits go two to a byte, the first in the high half
    return (data[start + (n >> 1)] >> (n % 2 === 0 ? 4 : 0)) & 15;
  };
  const value = (n: number) => number(n) / max;

  const frames: Strip[][] = [];

  for (let f = 0; f < frameCount; f++) {
    const frame: Strip[] = [];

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
    frames,
    start,
    bytes: data,
  };
}

/** One mesh that plays a decoded .strips file. `map` is the image of the flipbook. */
export function meshFromStrips(table: DecodedStrips, map: Texture) {
  const {
    columns,
    rows,
    frameCount,
    strips,
    bits,
    frameHeight,
    values,
    cuts,
    start,
    bytes,
  } = table;

  // the values of the file as a texture: a texel per strip, a row of texels per frame
  const count = frameCount * strips * values;
  const view = new DataView(bytes.buffer, bytes.byteOffset + start);
  const texels =
    bits === 16
      ? Float32Array.from(
          { length: count },
          (_, i) => view.getUint16(i * 2, true) / 65535
        )
      : bits === 8
      ? bytes.slice(start, start + count) // the bytes of the file, as they are
      : // two values of 4 bits to a byte, the first in its high half. Times 17: 15 becomes 255
        Uint8Array.from(
          { length: count },
          (_, i) =>
            ((bytes[start + (i >> 1)] >> (i % 2 === 0 ? 4 : 0)) & 15) * 17
        );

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
  geometry.setAttribute(
    "corner",
    new BufferAttribute(new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), 2)
  );
  geometry.setIndex([0, 2, 3, 0, 3, 1]);

  // the top and the bottom of each strip, as fractions of the frame: the same for every frame
  const stripRows = new Float32Array(strips * 2);

  for (let i = 0; i < strips; i++) {
    stripRows[i * 2] = cuts[i] / frameHeight;
    stripRows[i * 2 + 1] = cuts[i + 1] / frameHeight;
  }

  geometry.setAttribute(
    "stripRows",
    new InstancedBufferAttribute(stripRows, 2)
  );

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
        #include <encodings_fragment>
      }
    `,
  });

  return new Mesh(geometry, material);
}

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
    [u, v] = [
      (1 - Math.abs(v)) * (u < 0 ? -1 : 1),
      (1 - Math.abs(u)) * (v < 0 ? -1 : 1),
    ];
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
    weights: [
      1 - Math.max(right, down),
      Math.abs(right - down),
      Math.min(right, down),
    ],
  };
}

/** The strip that covers two strips of the same rows, as the vertex shader merges them. */
export function coverStrips(a: Strip, b: Strip): Strip {
  if (a.rightTop <= a.leftTop) return b;
  if (b.rightTop <= b.leftTop) return a;

  return {
    top: a.top,
    bottom: a.bottom,
    leftTop: Math.min(a.leftTop, b.leftTop),
    rightTop: Math.max(a.rightTop, b.rightTop),
    leftBottom: Math.min(a.leftBottom, b.leftBottom),
    rightBottom: Math.max(a.rightBottom, b.rightBottom),
  };
}

/** The part of the frame that the merged strips of some frames cover, from 0 to 1. */
export function coveredArea(table: DecodedStrips, views: number[]) {
  const frame = (view: number) =>
    table.frames[table.frameCount === 1 ? 0 : view];

  return frame(views[0])
    .map((strip, i) =>
      views
        .slice(1)
        .reduce((all, view) => coverStrips(all, frame(view)[i]), strip)
    )
    .reduce(
      (area, s) =>
        area +
        ((s.bottom - s.top) *
          (s.rightTop - s.leftTop + s.rightBottom - s.leftBottom)) /
          2,
      0
    );
}
