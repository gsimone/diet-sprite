/**
 * A point in two dimensions. Nothing in the package takes or returns one.
 */
export type Point = {
  x: number;
  y: number;
};

export * from "./DietSpriteGeometry";
export * from "./StackedQuadsGeometry";
export * from "./ClippedFlipbookGeometry";
export * from "./createClippedFlipbook";
export * from "./PolygonGenerator";
export * from "./filters";
export type { SpriteImage } from "./imageData";
