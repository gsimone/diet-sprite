export type ImpostorBits = 4 | 8 | 16;
export type ImpostorShape = "rectangles" | "trapezoids";

/** What the impostor is drawn with: one of the files that were baked for it. */
export type ImpostorSettings = {
  shape: ImpostorShape;
  bits: ImpostorBits;
  /** Blend the three views around the camera, or show the nearest one */
  blend: boolean;
};

export const DEFAULT_IMPOSTOR: ImpostorSettings = {
  shape: "trapezoids",
  bits: 8,
  blend: true,
};
