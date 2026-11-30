/**
 * What is measured in a pixel to tell if it is solid, against the threshold:
 * - `alpha` how opaque it is
 * - `luminance` how bright it looks, for sprites on a black background
 * - `value` the average of its red, green and blue
 */
export type Filter = "alpha" | "luminance" | "value";

/**
 * The filters under the names they had when they were functions.
 */
export const checkPointAlpha: Filter = "alpha";
export const checkPointLuminance: Filter = "luminance";
export const checkPointValue: Filter = "value";
