import { BufferAttribute, BufferGeometry } from "three";
import type { PolygonGenerator } from "./PolygonGenerator";

/**
 * A buffer of `count` numbers, filled with a point of three numbers for every vertex.
 */
export function fillBuffer(count: number, point: number[]): Float32Array {
  const buffer = new Float32Array(count);

  for (let i = 0; i < count; i++) {
    buffer[i * 3] = point[0];
    buffer[i * 3 + 1] = point[1];
    buffer[i * 3 + 2] = point[2];
  }

  return buffer;
}

/**
 * Adds a number to every item of a buffer whose items have `size` numbers, 2 or 3.
 */
export function addAxis(
  buffer: Float32Array,
  size: number,
  valueGenerator: (j: number) => number = () => Math.random()
): Float32Array {
  const newSize = size + 1;
  const newBuffer = new Float32Array((buffer.length / size) * newSize);

  for (let i = 0; i < buffer.length; i += size) {
    let j = (i / size) * newSize;

    newBuffer[j] = buffer[i];
    newBuffer[j + 1] = buffer[i + 1];

    if (size === 2) {
      newBuffer[j + 2] = valueGenerator(j);
    }

    if (size === 3) {
      newBuffer[j + 2] = buffer[i + 2];
      newBuffer[j + 3] = valueGenerator(j);
    }
  }

  return newBuffer;
}

/**
 * Fills a geometry with the attributes generated for a sprite.
 */
export function setGeometryFromPolygon(
  geometry: BufferGeometry,
  polygon: PolygonGenerator
) {
  const count = polygon.positions.length;

  const indexBA = new BufferAttribute(polygon.index, 1);
  const positionsBA = new BufferAttribute(polygon.positions, 3);
  const normalBA = new BufferAttribute(fillBuffer(count, [0, 0, 1]), 3);
  const uvBA = new BufferAttribute(polygon.uv, 2);

  // `reduction` is the name it had first
  geometry.userData.areaReduction = polygon.data.areaReduction;
  geometry.userData.reduction = polygon.data.areaReduction;

  geometry.setIndex(indexBA);
  geometry.setAttribute("position", positionsBA);
  geometry.setAttribute("normal", normalBA);
  geometry.setAttribute("uv", uvBA);
}
