//! The core of diet-sprite: tight geometry around the solid pixels of sprites and of the frames
//! of flipbooks, so that fewer transparent pixels are drawn.
//!
//! This is the only place where geometry is made. The `diet-sprite` command line (`main.rs`)
//! calls it on the images it decodes, and the npm package calls it through the WebAssembly
//! module of the `wasm/` crate, on pixels read with a canvas. Both get the same geometry from
//! the same pixels.
//!
//! A geometry is made in steps:
//!
//! - `scan_row_extents` finds the first and last solid pixel of every row, a `RowExtents`
//! - `pad_extents` and `merge_extents` widen them: padding, a geometry for several frames
//! - `bake_extents` makes the shape that the `Settings` ask for and returns a `Geometry`. A
//!   convex polygon comes from `fit_polygon`, or `fit_triangle` for 3 vertices. Stacked quads
//!   come from `get_stacked_bands`, or `get_stacked_trapezoids` when their sides lean
//!
//! `bake` does the three at once for a sprite. For the frames of a flipbook that are all cut on
//! the same rows, `get_shared_cuts` picks the rows, `get_quads_at` makes the quads of a frame and
//! `bake_quads` their geometry. `Strips` is the table of such quads that a `.strips` file holds.
//!
//! Pixels are counted from the top left of the sprite, with y pointing down. A `Geometry` has
//! positions from -0.5 to 0.5 with y pointing up.

/// A point of a sprite, in pixels from its top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A rectangle of an RGBA image. Slices of an atlas are scanned in place, without being copied.
#[derive(Clone, Copy)]
pub struct Pixels<'a> {
    pub data: &'a [u8],
    /// The width of the whole image, in pixels
    pub stride: usize,
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

/// The first and last solid column of every row, -1 when the row is empty.
#[derive(Clone)]
pub struct RowExtents {
    pub left: Vec<i32>,
    pub right: Vec<i32>,
}

/// The size of the rectangle a polygon has to stay in, with its origin at 0, 0.
#[derive(Clone, Copy)]
pub struct Bounds {
    pub width: f64,
    pub height: f64,
}

/// A rectangle in pixel space, covering the rows [top, bottom) and the columns [left, right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
}

/// A quad between the rows [top, bottom) whose left and right sides are free to lean: where each
/// of them is on its top row and on its bottom row, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trapezoid {
    pub top: i32,
    pub bottom: i32,
    pub left: (f64, f64),
    pub right: (f64, f64),
}

impl From<&Band> for Trapezoid {
    /// A rectangle is a quad whose sides don't lean.
    fn from(band: &Band) -> Trapezoid {
        Trapezoid {
            top: band.top,
            bottom: band.bottom,
            left: (band.left as f64, band.left as f64),
            right: (band.right as f64, band.right as f64),
        }
    }
}

impl Trapezoid {
    /// The area of the quad, in pixels.
    pub fn area(&self) -> f64 {
        (self.bottom - self.top) as f64
            * ((self.right.0 - self.left.0) + (self.right.1 - self.left.1))
            / 2.0
    }
}

/// The buffers of the geometry of a sprite.
pub struct Geometry {
    /// x, y and z for every vertex: x and y from -0.5 to 0.5 over the frame, y pointing up, z at 0
    pub positions: Vec<f32>,
    /// u and v for every vertex, in the whole image, v pointing up
    pub uv: Vec<f32>,
    /// Three vertices for every triangle, counter clockwise
    pub index: Vec<u32>,
    /// The share of the frame that the geometry doesn't cover: 1 for no geometry, under 0 for a
    /// geometry that is larger than the frame
    pub area_reduction: f64,
}

/// The shape of the geometry.
#[derive(Clone, Copy, PartialEq)]
pub enum Algorithm {
    /// A convex polygon with at most this many vertices. It stays inside the sprite when the
    /// `stay_inside` of the settings is on, with 4 vertices or more. A polygon has at least 3
    /// vertices: fewer are taken as 3, the triangle, which is free to leave the sprite
    ConvexHull { vertices: usize },
    /// Quads stacked on top of each other
    StackedQuads { quads: usize, split: Split },
}

/// How the height is divided between the stacked quads.
#[derive(Clone, Copy, PartialEq)]
pub enum Split {
    /// The cuts are placed where they give the smallest total area, for the sprite on its own
    Optimal,
    /// Every quad has the same height, over the height of the sprite
    Uniform,
    /// Every quad has the same height, over the same rows for every sprite: the quads are the
    /// same for every frame of a flipbook, only their width changes. The rows [top, bottom) are
    /// the ones the quads share between them, the whole height of the image when there are none
    Grid { rows: Option<(usize, usize)> },
}

/// The shape of each of the stacked quads.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum QuadShape {
    /// Its left and right sides are vertical: it is as wide as the sprite is at its widest there
    #[default]
    Rectangle,
    /// Its left and right sides lean to follow the sprite: the same four vertices, around less
    Trapezoid,
}

const EPSILON: f64 = 1e-6;

/// The smallest alpha byte for which `alpha / 255 > threshold`, 256 when there is none.
pub fn min_alpha(threshold: f64) -> u32 {
    let mut alpha = 0;
    while alpha < 256 && !(alpha as f64 / 255.0 > threshold) {
        alpha += 1;
    }
    alpha
}

/// The pixels tested at once when looking for the solid span of a row.
const BLOCK: usize = 16;

/// Tells if any of the pixels of a block is solid. There is no early exit on purpose: the loop
/// compiles to a handful of vector instructions, which is what makes skipping empty space fast.
#[inline]
fn has_solid(block: &[u8], min_alpha: u8) -> bool {
    let mut max = 0;
    for pixel in block.chunks_exact(4) {
        max = max.max(pixel[3]);
    }
    max >= min_alpha
}

/// Finds the first and last solid pixel of every row from the alpha byte alone: a pixel is solid
/// when its alpha is `min_alpha` or more, see `min_alpha`. Empty space is skipped a block at a
/// time, from both ends of the row.
pub fn scan_row_extents_alpha(pixels: &Pixels, min_alpha: u32) -> RowExtents {
    let mut left = vec![-1; pixels.height];
    let mut right = vec![-1; pixels.height];

    // no alpha byte is high enough
    let Ok(min_alpha) = u8::try_from(min_alpha) else {
        return RowExtents { left, right };
    };

    let is_solid = |p: &[u8]| p[3] >= min_alpha;

    for y in 0..pixels.height {
        let start = ((pixels.y + y) * pixels.stride + pixels.x) * 4;
        let row = &pixels.data[start..start + pixels.width * 4];

        // skip the empty blocks at the start of the row, then look inside of the first that isn't
        let skipped = row
            .chunks_exact(BLOCK * 4)
            .take_while(|block| !has_solid(block, min_alpha))
            .count()
            * BLOCK;

        let Some(first) = row[skipped * 4..].chunks_exact(4).position(is_solid) else {
            continue;
        };

        // the same from the end of the row, where the blocks are aligned to the end
        let rest = &row[(skipped + first) * 4..];
        let skipped_end = rest
            .rchunks_exact(BLOCK * 4)
            .take_while(|block| !has_solid(block, min_alpha))
            .count()
            * BLOCK;
        let last = rest[..rest.len() - skipped_end * 4]
            .chunks_exact(4)
            .rposition(is_solid)
            .unwrap();

        left[y] = (skipped + first) as i32;
        right[y] = (skipped + first + last) as i32;
    }

    RowExtents { left, right }
}

/// The same scan one pixel at a time: what the tests check `scan_row_extents_alpha` against.
pub fn scan_row_extents_alpha_simple(pixels: &Pixels, min_alpha: u32) -> RowExtents {
    let mut left = vec![-1; pixels.height];
    let mut right = vec![-1; pixels.height];

    for y in 0..pixels.height {
        let start = ((pixels.y + y) * pixels.stride + pixels.x) * 4;
        let row = &pixels.data[start..start + pixels.width * 4];

        let Some(first) = row.chunks_exact(4).position(|p| p[3] as u32 >= min_alpha) else {
            continue;
        };
        let last = row
            .chunks_exact(4)
            .rposition(|p| p[3] as u32 >= min_alpha)
            .unwrap();

        left[y] = first as i32;
        right[y] = last as i32;
    }

    RowExtents { left, right }
}

/// What is measured in a pixel to tell if it is solid.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    /// How opaque it is
    Alpha,
    /// How bright it looks, for sprites on a black background
    Luminance,
    /// The average of its red, green and blue
    Value,
}

/// Tells if a pixel is solid.
fn is_solid(settings: &Settings, pixel: &[u8]) -> bool {
    let (r, g, b, a) = (
        pixel[0] as f64,
        pixel[1] as f64,
        pixel[2] as f64,
        pixel[3] as f64,
    );
    let threshold = settings.threshold;

    if let Some([kr, kg, kb]) = settings.transparent_color {
        let dr = (r - kr as f64) / 255.0;
        let dg = (g - kg as f64) / 255.0;
        let db = (b - kb as f64) / 255.0;

        // from 0 for the same color to 1 for black against white
        if (dr * dr + dg * dg + db * db).sqrt() / 3f64.sqrt() <= threshold {
            return false;
        }
    }

    match settings.filter {
        Filter::Alpha => a / 255.0 > threshold,
        Filter::Luminance => {
            0.2126 * (r / 255.0) + 0.7152 * (g / 255.0) + 0.0722 * (b / 255.0) > threshold
        }
        Filter::Value => (r + g + b) / (255.0 * 3.0) > threshold,
    }
}

/// Finds the first and last solid pixel of every row, for any filter. Rows are walked from both
/// ends towards the middle, so the inside of the sprite is never read.
pub fn scan_row_extents(pixels: &Pixels, settings: &Settings) -> RowExtents {
    // the alpha byte alone can be tested many pixels at a time
    if settings.filter == Filter::Alpha && settings.transparent_color.is_none() {
        return scan_row_extents_alpha(pixels, min_alpha(settings.threshold));
    }

    let mut left = vec![-1; pixels.height];
    let mut right = vec![-1; pixels.height];

    for y in 0..pixels.height {
        let start = ((pixels.y + y) * pixels.stride + pixels.x) * 4;
        let row = &pixels.data[start..start + pixels.width * 4];

        let Some(first) = row.chunks_exact(4).position(|p| is_solid(settings, p)) else {
            continue;
        };

        left[y] = first as i32;
        right[y] = row
            .chunks_exact(4)
            .rposition(|p| is_solid(settings, p))
            .unwrap() as i32;
    }

    RowExtents { left, right }
}

/// The number of solid pixels, holes included: what the area of a geometry is measured against.
/// It reads every pixel, which no geometry needs.
pub fn count_solid(pixels: &Pixels, settings: &Settings) -> usize {
    (0..pixels.height)
        .map(|y| {
            let start = ((pixels.y + y) * pixels.stride + pixels.x) * 4;

            pixels.data[start..start + pixels.width * 4]
                .chunks_exact(4)
                .filter(|p| is_solid(settings, p))
                .count()
        })
        .sum()
}

/// The outer corners of the solid span of every row: the leftmost and rightmost corner on each of
/// the lines between two rows.
pub fn extreme_points(extents: &RowExtents) -> Vec<Point> {
    let rows = extents.left.len();
    let mut points = Vec::with_capacity((rows + 1) * 2);

    for y in 0..=rows {
        let mut l = f64::INFINITY;
        let mut r = f64::NEG_INFINITY;

        for row in [y as isize - 1, y as isize] {
            if row < 0 || row as usize == rows || extents.left[row as usize] == -1 {
                continue;
            }
            l = l.min(extents.left[row as usize] as f64);
            r = r.max(extents.right[row as usize] as f64 + 1.0);
        }

        if r > l {
            points.push(Point { x: l, y: y as f64 });
            points.push(Point { x: r, y: y as f64 });
        }
    }

    points
}

/// The convex hull of points, by Andrew's monotone chain. The vertices come in the order that the
/// convex hull library by Project Nayuki gives them, which the package used before this crate.
/// `hull_of_rows` makes the same hull faster for the rows of a sprite.
pub fn make_hull(points: &[Point]) -> Vec<Point> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| {
        a.x.partial_cmp(&b.x)
            .unwrap()
            .then(a.y.partial_cmp(&b.y).unwrap())
    });

    if sorted.len() <= 1 {
        return sorted;
    }

    let chain = |points: &mut dyn Iterator<Item = &Point>| {
        let mut hull: Vec<Point> = Vec::new();
        for &p in points {
            while hull.len() >= 2 {
                let q = hull[hull.len() - 1];
                let r = hull[hull.len() - 2];
                if (q.x - r.x) * (p.y - r.y) >= (q.y - r.y) * (p.x - r.x) {
                    hull.pop();
                } else {
                    break;
                }
            }
            hull.push(p);
        }
        hull.pop();
        hull
    };

    let mut upper = chain(&mut sorted.iter());
    let lower = chain(&mut sorted.iter().rev());

    if upper.len() == 1 && lower.len() == 1 && upper[0] == lower[0] {
        return upper;
    }

    upper.extend(lower);
    upper
}

/// The convex hull of the solid pixels of a sprite: what `make_hull` gives for the
/// `extreme_points` of its rows, vertex for vertex.
///
/// The points of the rows come sorted from top to bottom, then from left to right, so they are
/// not sorted again: the hull is made in that order, the same way with x and y swapped. That
/// lists its vertices in the opposite direction and from a different one, so they are put back
/// in the order of `make_hull`: from the leftmost of them, the highest when there are several.
pub fn hull_of_rows(extents: &RowExtents) -> Vec<Point> {
    let points = extreme_points(extents);

    let chain = |points: &mut dyn Iterator<Item = &Point>| {
        let mut hull: Vec<Point> = Vec::new();
        for &p in points {
            while let [.., r, q] = hull[..] {
                if (q.y - r.y) * (p.x - r.x) >= (q.x - r.x) * (p.y - r.y) {
                    hull.pop();
                } else {
                    break;
                }
            }
            hull.push(p);
        }
        hull.pop();
        hull
    };

    let mut hull = chain(&mut points.iter());

    hull.extend(chain(&mut points.iter().rev()));
    hull.reverse();

    let first = (0..hull.len())
        .min_by(|&a, &b| {
            let (a, b) = (hull[a], hull[b]);

            a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
        })
        .unwrap_or(0);

    hull.rotate_left(first);
    hull
}

/// The area of a polygon, whichever way its vertices turn.
pub fn calc_polygon_area(vertices: &[Point]) -> f64 {
    let mut total = 0.0;

    for i in 0..vertices.len() {
        let next = if i == vertices.len() - 1 { 0 } else { i + 1 };
        total += vertices[i].x * vertices[next].y * 0.5;
        total -= vertices[next].x * vertices[i].y * 0.5;
    }

    total.abs()
}

fn cross(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ax * by - ay * bx
}

fn calculate_intersection(p1: Point, p2: Point, p3: Point, p4: Point) -> Point {
    let c2x = p3.x - p4.x;
    let c3x = p1.x - p2.x;
    let c2y = p3.y - p4.y;
    let c3y = p1.y - p2.y;

    let d = c3x * c2y - c3y * c2x;

    let u1 = p1.x * p2.y - p1.y * p2.x;
    let u4 = p3.x * p4.y - p3.y * p4.x;

    Point {
        x: (u1 * c2x - c3x * u4) / d,
        y: (u1 * c2y - c3y * u4) / d,
    }
}

/// Where the ray starting from a point inside the bounds leaves them.
fn exit_bounds(origin: Point, dx: f64, dy: f64, bounds: Bounds) -> Point {
    let Bounds { width, height } = bounds;
    let time = |from: f64, d: f64, size: f64| {
        if d > 0.0 {
            (size - from) / d
        } else if d < 0.0 {
            -from / d
        } else {
            f64::INFINITY
        }
    };
    let tx = time(origin.x, dx, width);
    let ty = time(origin.y, dy, height);
    let clamp = |v: f64, max: f64| v.max(0.0).min(max);

    if tx <= ty {
        Point {
            x: if dx > 0.0 { width } else { 0.0 },
            y: clamp(origin.y + tx.max(0.0) * dy, height),
        }
    } else {
        Point {
            x: clamp(origin.x + ty.max(0.0) * dx, width),
            y: if dy > 0.0 { height } else { 0.0 },
        }
    }
}

/// The position of a point of the border along the perimeter of the bounds.
fn perimeter_position(p: Point, bounds: Bounds) -> f64 {
    let Bounds { width, height } = bounds;

    if p.y.abs() < EPSILON {
        p.x
    } else if (p.x - width).abs() < EPSILON {
        width + p.y
    } else if (p.y - height).abs() < EPSILON {
        width + height + (width - p.x)
    } else {
        2.0 * width + height + (height - p.y)
    }
}

/// The vertices that replace the two ends of a collapsed edge: one where its neighbours meet, or
/// the path that follows the border of the bounds between them. Never more than 6.
#[derive(Clone, Copy)]
struct Replacement {
    points: [Point; 6],
    len: usize,
}

impl Replacement {
    fn new() -> Self {
        Replacement {
            points: [Point { x: 0.0, y: 0.0 }; 6],
            len: 0,
        }
    }

    fn push(&mut self, p: Point) {
        self.points[self.len] = p;
        self.len += 1;
    }

    fn as_slice(&self) -> &[Point] {
        &self.points[..self.len]
    }
}

fn follow_bounds(from: Point, to: Point, forward: bool, bounds: Bounds) -> Replacement {
    let Bounds { width, height } = bounds;
    let perimeter = 2.0 * (width + height);
    // how far along the border one is after the other, the way it is followed. The two are on
    // the border, so they are a perimeter apart at most, one way or the other: the remainder of
    // a division that the sum would otherwise be the only one to need
    let distance = |a: f64, b: f64| {
        let mut distance = (if forward { b - a } else { a - b }) + perimeter;

        for _ in 0..2 {
            if distance >= perimeter {
                distance -= perimeter;
            }
        }

        distance
    };

    let start = perimeter_position(from, bounds);
    let length = distance(start, perimeter_position(to, bounds));

    let mut replacement = Replacement::new();
    replacement.push(from);

    if length < EPSILON || perimeter - length < EPSILON {
        return replacement;
    }

    let mut corners = [
        (0.0, 0.0, 0.0),
        (width, 0.0, width),
        (width, height, width + height),
        (0.0, height, 2.0 * width + height),
    ]
    .map(|(x, y, at)| (Point { x, y }, distance(start, at)));

    // in the order they are met, which a sort made for long lists is not needed for
    for i in 1..corners.len() {
        let mut j = i;

        while j > 0 && corners[j].1 < corners[j - 1].1 {
            corners.swap(j, j - 1);
            j -= 1;
        }
    }

    for (corner, d) in corners {
        if d > EPSILON && d < length - EPSILON {
            replacement.push(corner);
        }
    }

    replacement.push(to);
    replacement
}

fn get_replacement(
    a: Point,
    b: Point,
    c: Point,
    d: Point,
    bounds: Option<Bounds>,
    forward: bool,
) -> Replacement {
    // the neighbours of the edge, as rays going out of the polygon from B and from C
    let ux = b.x - a.x;
    let uy = b.y - a.y;
    let vx = c.x - d.x;
    let vy = c.y - d.y;

    let denominator = cross(ux, uy, vx, vy);

    if denominator != 0.0 {
        let t = cross(c.x - b.x, c.y - b.y, vx, vy) / denominator;
        let s = cross(c.x - b.x, c.y - b.y, ux, uy) / denominator;

        if t > 0.0 && s > 0.0 {
            let intersection = calculate_intersection(a, b, c, d);
            let inside = match bounds {
                None => true,
                Some(bounds) => {
                    intersection.x >= -EPSILON
                        && intersection.y >= -EPSILON
                        && intersection.x <= bounds.width + EPSILON
                        && intersection.y <= bounds.height + EPSILON
                }
            };

            if inside {
                let mut replacement = Replacement::new();
                replacement.push(intersection);
                return replacement;
            }
        }
    }

    match bounds {
        // without bounds there is nothing to close the polygon with
        None => Replacement::new(),
        Some(bounds) => follow_bounds(
            exit_bounds(b, ux, uy, bounds),
            exit_bounds(c, vx, vy, bounds),
            forward,
            bounds,
        ),
    }
}

/// How many vertices collapsing an edge removes, when it can't be collapsed
const NEVER: i32 = i32::MIN;

/// A vertex of a polygon that is simplified, and the edge that starts from it.
#[derive(Clone, Copy)]
struct Edge {
    point: Point,
    /// The edge is on the border of the bounds
    fixed: bool,
    /// How many vertices collapsing the edge removes
    removed: i32,
    /// and the area it adds
    area: f64,
    /// The side of the hull that the edge lies on, `BORDER` when it follows the border of the
    /// bounds instead
    side: usize,
}

struct Simplifier {
    edges: Vec<Edge>,
    bounds: Option<Bounds>,
    forward: bool,
}

/// The side of an edge that is not on a side of the hull.
const BORDER: usize = usize::MAX;

/// What collapsing the edges of a hull one by one gives.
struct Collapsed {
    points: Vec<Point>,
    /// The polygon had to be closed with the border of the bounds
    closed_by_bounds: bool,
    /// The sides of the hull that still had an edge on them when `keep` vertices were left, in
    /// order: the ones that were the cheapest to keep. None when the hull has no more sides
    /// than that to start with, and all of them are kept
    kept: Option<Vec<usize>>,
}

impl Simplifier {
    fn at(&self, i: isize) -> usize {
        let l = self.edges.len() as isize;
        (((i % l) + l) % l) as usize
    }

    fn point(&self, i: isize) -> Point {
        self.edges[self.at(i)].point
    }

    fn replacement(&self, i: usize) -> Replacement {
        let i = i as isize;
        get_replacement(
            self.point(i - 1),
            self.point(i),
            self.point(i + 1),
            self.point(i + 2),
            self.bounds,
            self.forward,
        )
    }

    fn update(&mut self, i: isize) {
        let i = self.at(i);
        self.edges[i].removed = NEVER;

        if self.edges[i].fixed {
            return;
        }

        let b = self.edges[i].point;
        let c = self.point(i as isize + 1);
        let replacement = self.replacement(i);

        if replacement.len == 0 {
            return;
        }

        let area = if replacement.len == 1 {
            let p = replacement.points[0];
            ((p.x * (b.y - c.y) + b.x * (c.y - p.y) + c.x * (p.y - b.y)) / 2.0).abs()
        } else {
            let mut polygon = Vec::with_capacity(replacement.len + 2);
            polygon.push(b);
            polygon.extend_from_slice(replacement.as_slice());
            polygon.push(c);
            calc_polygon_area(&polygon)
        };

        if area < f64::INFINITY {
            self.edges[i].removed = 2 - replacement.len as i32;
            self.edges[i].area = area;
        }
    }
}

/// Simplifies a convex hull to a number of points by collapsing the edge that adds the smallest
/// area, without leaving the bounds when there are some. Also tells if the polygon had to be
/// closed with the border of the bounds.
///
/// This is the first step of `fit_polygon`, which then looks for a smaller polygon: use that one
/// for the polygon of a sprite.
pub fn simplify_convex_hull(
    convex_hull: &[Point],
    desired: usize,
    bounds: Option<Bounds>,
) -> (Vec<Point>, bool) {
    let collapsed = collapse_edges(convex_hull, desired, bounds, 0);

    (collapsed.points, collapsed.closed_by_bounds)
}

fn collapse_edges(
    convex_hull: &[Point],
    desired: usize,
    bounds: Option<Bounds>,
    keep: usize,
) -> Collapsed {
    let points = convex_hull.to_vec();
    let mut closed_by_bounds = false;
    let n = points.len();
    // the sides that edges are still on, in the order of the hull: they go around it, from
    // wherever the edges start
    let sides_of = |edges: &[Edge]| {
        let mut sides: Vec<usize> = edges
            .iter()
            .map(|edge| edge.side)
            .filter(|&s| s != BORDER)
            .collect();
        let first = (0..sides.len()).min_by_key(|&i| sides[i]).unwrap_or(0);

        sides.rotate_left(first);
        sides
    };

    if n <= desired {
        return Collapsed {
            points,
            closed_by_bounds,
            kept: None,
        };
    }

    // which side each edge is on only matters when some have to be left out
    let track = n > keep;
    let mut kept = None;

    let edges = (0..n)
        .map(|i| {
            let a = points[i];
            let b = points[(i + 1) % n];

            Edge {
                point: a,
                fixed: match bounds {
                    None => false,
                    Some(bounds) => {
                        (a.x == b.x && (a.x == 0.0 || a.x == bounds.width))
                            || (a.y == b.y && (a.y == 0.0 || a.y == bounds.height))
                    }
                },
                removed: NEVER,
                area: 0.0,
                side: i,
            }
        })
        .collect();

    // the border is followed in the direction the polygon is wound in
    let mut winding = 0.0;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        winding += cross(a.x, a.y, b.x, b.y);
    }

    let mut s = Simplifier {
        edges,
        bounds,
        forward: winding > 0.0,
    };

    for i in 0..n {
        s.update(i as isize);
    }

    while s.edges.len() > desired {
        let l = s.edges.len();
        let mut smallest: Option<usize> = None;

        if track && kept.is_none() && l <= keep {
            kept = Some(sides_of(&s.edges));
        }

        // the edge that removes the most vertices, and adds the smallest area among those
        for k in 1..=l {
            let i = k % l;

            let edge = &s.edges[i];

            if edge.removed == NEVER {
                continue;
            }

            let better = match smallest {
                None => true,
                Some(best) => {
                    let best = &s.edges[best];

                    edge.removed > best.removed
                        || (edge.removed == best.removed && edge.area < best.area)
                }
            };

            if better {
                smallest = Some(i);
            }
        }

        // no edge can be collapsed, eg. the hull is a parallelogram
        let Some(smallest) = smallest else { break };

        if s.edges[smallest].removed < 1 {
            closed_by_bounds = true;
        }

        let next = s.at(smallest as isize + 1);
        let replacement = s.replacement(smallest);
        let len = replacement.len;
        let after = s.edges[next];

        // the two ends of the collapsed edge are replaced with the new vertices: the first one
        // of the list when the edge wraps around its end
        let (inserted, replaced) = if next > smallest {
            (smallest, 2)
        } else {
            s.edges.pop();
            (0, 1)
        };

        for (k, &point) in replacement.as_slice().iter().enumerate() {
            // the edges between the new vertices are on the border, the last one continues the
            // edge after the collapsed one
            let edge = Edge {
                point,
                fixed: k < len - 1 || after.fixed,
                removed: NEVER,
                area: 0.0,
                side: if k < len - 1 { BORDER } else { after.side },
            };

            if k < replaced {
                s.edges[inserted + k] = edge;
            } else {
                s.edges.insert(inserted + k, edge);
            }
        }

        if len < replaced {
            s.edges.remove(inserted + len);
        }

        for i in inserted as isize - 2..=(inserted + len) as isize {
            s.update(i);
        }
    }

    Collapsed {
        kept: track.then(|| kept.unwrap_or_else(|| sides_of(&s.edges))),
        points: s.edges.iter().map(|edge| edge.point).collect(),
        closed_by_bounds,
    }
}

/// The smallest circle around points: its center and its radius.
fn enclosing_circle(points: &[Point]) -> (Point, f64) {
    let distance = |a: Point, b: Point| ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
    let inside = |circle: (Point, f64), p: Point| distance(circle.0, p) <= circle.1 + 1e-10;
    let around_two = |a: Point, b: Point| {
        (
            Point {
                x: (a.x + b.x) / 2.0,
                y: (a.y + b.y) / 2.0,
            },
            distance(a, b) / 2.0,
        )
    };
    let around_three = |a: Point, b: Point, c: Point| {
        let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));

        // on a line: the two that are the furthest apart
        if d.abs() < 1e-10 {
            let (ab, bc, ca) = (distance(a, b), distance(b, c), distance(c, a));
            return if ab >= bc && ab >= ca {
                around_two(a, b)
            } else if bc >= ca {
                around_two(b, c)
            } else {
                around_two(c, a)
            };
        }

        let (a2, b2, c2) = (
            a.x * a.x + a.y * a.y,
            b.x * b.x + b.y * b.y,
            c.x * c.x + c.y * c.y,
        );
        let center = Point {
            x: (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d,
            y: (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d,
        };

        (center, distance(center, a))
    };

    // in a mixed order, which is what keeps this fast, but always the same one
    let mut points = points.to_vec();
    let mut seed = 0x9e3779b9u32;
    for i in (1..points.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        points.swap(i, seed as usize % (i + 1));
    }

    let Some(&first) = points.first() else {
        return (Point { x: 0.0, y: 0.0 }, 0.0);
    };
    let mut circle = (first, 0.0);

    // a point outside of the circle so far is on the border of the next one
    for i in 1..points.len() {
        if inside(circle, points[i]) {
            continue;
        }
        circle = (points[i], 0.0);

        for j in 0..i {
            if inside(circle, points[j]) {
                continue;
            }
            circle = around_two(points[i], points[j]);

            for k in 0..j {
                if !inside(circle, points[k]) {
                    circle = around_three(points[i], points[j], points[k]);
                }
            }
        }
    }

    circle
}

/// A triangle with three equal sides around points: the one around their smallest circle.
/// It is much larger than the points and doesn't care for the image they are in. It is what
/// `fit_triangle` starts from, and what it returns when it finds nothing smaller.
pub fn enclosing_triangle(points: &[Point]) -> Vec<Point> {
    let (center, radius) = enclosing_circle(points);

    (0..3)
        .map(|i| {
            // from the top one, a third of a turn apart, twice as far as the circle
            let angle =
                -std::f64::consts::FRAC_PI_2 + (i as f64 * 2.0 * std::f64::consts::PI) / 3.0;
            Point {
                x: center.x + 2.0 * radius * angle.cos(),
                y: center.y + 2.0 * radius * angle.sin(),
            }
        })
        .collect()
}

/// The smallest convex polygon that is found around a hull without leaving a rectangle: what
/// `fit_polygon` gives within bounds.
pub fn simplify_convex_hull_within(
    convex_hull: &[Point],
    desired: usize,
    bounds: Bounds,
) -> Vec<Point> {
    fit_polygon(convex_hull, desired, Some(bounds))
}

/// When a polygon had to be closed with the border of its bounds, the tighter bounding box of
/// the hull is tried as well, and the smaller of the two is kept.
fn or_in_bounding_box(collapsed: Collapsed, convex_hull: &[Point], desired: usize) -> Vec<Point> {
    let in_bounds = collapsed.points;

    if !collapsed.closed_by_bounds {
        return in_bounds;
    }

    let mut left = f64::INFINITY;
    let mut top = f64::INFINITY;
    let mut right = f64::NEG_INFINITY;
    let mut bottom = f64::NEG_INFINITY;

    for p in convex_hull {
        left = left.min(p.x);
        top = top.min(p.y);
        right = right.max(p.x);
        bottom = bottom.max(p.y);
    }

    let moved: Vec<Point> = convex_hull
        .iter()
        .map(|p| Point {
            x: p.x - left,
            y: p.y - top,
        })
        .collect();
    let in_bounding_box: Vec<Point> = simplify_convex_hull(
        &moved,
        desired,
        Some(Bounds {
            width: right - left,
            height: bottom - top,
        }),
    )
    .0
    .iter()
    .map(|p| Point {
        x: p.x + left,
        y: p.y + top,
    })
    .collect();

    if calc_polygon_area(&in_bounding_box) < calc_polygon_area(&in_bounds) {
        in_bounding_box
    } else {
        in_bounds
    }
}

/// The polygons around a convex hull whose sides each lie on a side of the hull: the ones that
/// collapsing edges can give, and the ones it misses. Within bounds, the border closes the polygon
/// where two of its sides in a row meet outside.
struct Flush<'a> {
    hull: &'a [Point],
    bounds: Option<Bounds>,
    forward: bool,
    /// The sum of the cross products of the vertices before each one, each with the next
    turned: Vec<f64>,
    /// For every side: the way it goes, and the cross product of its two ends
    lines: Vec<(f64, f64, f64)>,
}

impl Flush<'_> {
    fn new(hull: &[Point], bounds: Option<Bounds>) -> Flush<'_> {
        let n = hull.len();
        let mut turned = Vec::with_capacity(n + 1);
        let mut lines = Vec::with_capacity(n);
        let mut total = 0.0;

        for i in 0..n {
            let (a, b) = (hull[i], hull[(i + 1) % n]);
            let turn = cross(a.x, a.y, b.x, b.y);

            turned.push(total);
            lines.push((b.x - a.x, b.y - a.y, turn));
            total += turn;
        }
        turned.push(total);

        Flush {
            hull,
            bounds,
            // the border is followed in the direction the hull is wound in
            forward: total > 0.0,
            turned,
            lines,
        }
    }

    fn area(&self) -> f64 {
        self.turned[self.hull.len()].abs() / 2.0
    }

    /// Where side `i` of the hull meets side `j` when the two are made longer, if that is past
    /// the first, before the second, and inside of the bounds.
    fn meet(&self, i: usize, j: usize) -> Option<Point> {
        let (ux, uy, on_u) = self.lines[i];
        let (vx, vy, on_v) = self.lines[j];
        let turn = cross(ux, uy, vx, vy);

        // the hull has to turn less than half a turn between the two
        if turn == 0.0 || (turn > 0.0) != self.forward {
            return None;
        }

        let meet = Point {
            x: (on_v * ux - on_u * vx) / turn,
            y: (on_v * uy - on_u * vy) / turn,
        };

        match self.bounds {
            Some(bounds)
                if meet.x < -EPSILON
                    || meet.y < -EPSILON
                    || meet.x > bounds.width + EPSILON
                    || meet.y > bounds.height + EPSILON =>
            {
                None
            }
            _ => Some(meet),
        }
    }

    /// The area between the hull and a path that leaves it at the end of side `i` and comes
    /// back to it at the start of side `j`.
    fn between(&self, i: usize, j: usize, path: &[Point]) -> f64 {
        let n = self.hull.len();
        let (from, to) = ((i + 1) % n, j);
        let (b, c) = (self.hull[from], self.hull[to]);
        let (first, last) = (path[0], path[path.len() - 1]);

        let mut outside = cross(b.x, b.y, first.x, first.y) + cross(last.x, last.y, c.x, c.y);
        for pair in path.windows(2) {
            outside += cross(pair[0].x, pair[0].y, pair[1].x, pair[1].y);
        }

        // what the hull has on the way from B to C
        let inside = if to >= from {
            self.turned[to] - self.turned[from]
        } else {
            self.turned[n] - self.turned[from] + self.turned[to]
        };

        (outside - inside).abs() / 2.0
    }

    /// How the polygon goes from side `i` of the hull to side `j` when it has no side in
    /// between: the vertices on the way.
    fn link(&self, i: usize, j: usize) -> Replacement {
        let n = self.hull.len();
        let mut path = Replacement::new();

        if (i + 1) % n == j {
            // sides that follow each other already meet, on the hull
            path.push(self.hull[j]);
        } else if let Some(meet) = self.meet(i, j) {
            path.push(meet);
        } else {
            // the border of the bounds takes the polygon from one to the other
            path = get_replacement(
                self.hull[i],
                self.hull[(i + 1) % n],
                self.hull[j],
                self.hull[(j + 1) % n],
                self.bounds,
                self.forward,
            );
        }

        path
    }

    /// The number of vertices on the way from side `i` to side `j`, and the area that going
    /// from one to the other without a side in between adds to the hull.
    fn cost(&self, i: usize, j: usize) -> Option<(usize, f64)> {
        if (i + 1) % self.hull.len() == j {
            return Some((1, 0.0));
        }
        if let Some(meet) = self.meet(i, j) {
            return Some((1, self.between(i, j, &[meet])));
        }

        let path = self.link(i, j);

        (path.len > 0).then(|| (path.len, self.between(i, j, path.as_slice())))
    }

    /// The smallest triangle under an area that has a side on side `i` of the hull, the next
    /// on side `j`, and the last one through a vertex of the hull that is in its middle: of the
    /// lines through a point that close a corner, that is the one that leaves the least in it.
    fn pivoted(&self, i: usize, j: usize, mut limit: f64) -> Option<([Point; 3], f64)> {
        let n = self.hull.len();
        let corner = self.meet(i, j)?;
        let (ux, uy, _) = self.lines[i];
        let (vx, vy, _) = self.lines[j];
        let turn = cross(ux, uy, vx, vy);
        let winding = if self.forward { 1.0 } else { -1.0 };
        let mut best = None;

        // the vertices from the end of the second side to the start of the first
        let mut e = (j + 1) % n;

        loop {
            let p = self.hull[e];

            // the ends of the side that has the vertex in its middle: one on each of the two
            // other sides, as far from the corner on one as the vertex is from the other
            let (rx, ry) = (2.0 * (p.x - corner.x), 2.0 * (p.y - corner.y));
            let back = cross(rx, ry, vx, vy) / -turn;
            let ahead = cross(rx, ry, ux, uy) / -turn;

            if back > 0.0 && ahead > 0.0 {
                let on_first = Point {
                    x: corner.x - back * ux,
                    y: corner.y - back * uy,
                };
                let on_second = Point {
                    x: corner.x + ahead * vx,
                    y: corner.y + ahead * vy,
                };
                let (wx, wy) = (on_first.x - on_second.x, on_first.y - on_second.y);
                let (px, py, _) = self.lines[(e + n - 1) % n];
                let (qx, qy, _) = self.lines[e];

                // it only touches the hull there when it turns no more than the sides around
                // the vertex do
                if winding * cross(px, py, wx, wy) >= 0.0 && winding * cross(wx, wy, qx, qy) >= 0.0
                {
                    let area = (back * ahead * turn).abs() / 2.0;

                    if area < limit {
                        limit = area;
                        best = Some(([corner, on_second, on_first], area));
                    }
                }
            }

            if e == i {
                break;
            }
            e = (e + 1) % n;
        }

        best
    }

    /// The vertices of the polygon that has a side on each of these sides of the hull.
    fn polygon(&self, sides: &[usize]) -> Vec<Point> {
        let mut points = Vec::with_capacity(sides.len());

        for (k, &side) in sides.iter().enumerate() {
            let path = self.link(side, sides[(k + 1) % sides.len()]);
            points.extend_from_slice(path.as_slice());
        }

        points
    }

    /// The smallest polygon of at most `desired` vertices with its sides among the candidates,
    /// if one adds less than `limit` to the area of the hull: its sides. Candidates are sides of
    /// the hull, in order.
    ///
    /// Going from a side to a later one without a side in between adds more area the further
    /// the second one is, since taking a side out of a polygon never makes it smaller. That is
    /// what keeps this short: a link that adds more than the limit rules out every longer one.
    fn smallest(&self, candidates: &[usize], desired: usize, mut limit: f64) -> Option<Vec<usize>> {
        let m = candidates.len();

        // for every candidate, the links to the ones after it that are worth taking: the
        // vertices each takes and the area it adds. The last one possible is back to itself
        let mut first = Vec::with_capacity(m + 1);
        let mut counts: Vec<u8> = Vec::with_capacity(m * 4);
        let mut areas: Vec<f64> = Vec::with_capacity(m * 4);

        for from in 0..m {
            first.push(counts.len());

            for distance in 1..=m {
                match self.cost(candidates[from], candidates[(from + distance) % m]) {
                    Some((count, area)) if area < limit => {
                        counts.push(count as u8);
                        areas.push(area);
                    }
                    _ => break,
                }
            }
        }
        first.push(counts.len());

        // no polygon under the limit goes past the candidates that one of them can reach
        // without having a side on one of them: every one of these is tried as a side
        let reach = |from: usize| first[from + 1] - first[from];
        let anchor = (0..m).min_by_key(|&from| reach(from))?;
        let furthest = (0..m).map(reach).max()?;

        if furthest == 0 {
            return None;
        }

        let stride = desired + 1;
        let mut best = None;
        let mut added = vec![0.0; (m + 1) * stride];
        let mut previous = vec![0u32; (m + 1) * stride];

        for start in (1..=reach(anchor)).map(|distance| (anchor + distance) % m) {
            // the smallest area added by going from the start to the candidate that is `t` after
            // it with a number of vertices, the last one being the start itself again
            added.fill(f64::INFINITY);
            added[0] = 0.0;

            for u in 0..m {
                let from = (start + u) % m;

                // a link takes at least a vertex and goes no further than the furthest: the
                // vertices that it took to come here, and that still leave enough to go back
                let fewest = u.div_ceil(furthest);
                let most = desired as isize - (m - u).div_ceil(furthest) as isize;

                if most < fewest as isize {
                    continue;
                }

                let most = most as usize;

                for link in first[from]..first[from + 1] {
                    let t = u + 1 + link - first[from];
                    let count = counts[link] as usize;

                    if t > m {
                        break;
                    }

                    for vertices in count + fewest..=(count + most).min(desired) {
                        let total = added[u * stride + vertices - count] + areas[link];

                        if total < limit && total < added[t * stride + vertices] {
                            added[t * stride + vertices] = total;
                            previous[t * stride + vertices] = u as u32;
                        }
                    }
                }
            }

            let Some((mut vertices, &total)) = added[m * stride..]
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .filter(|(_, total)| total.is_finite())
            else {
                continue;
            };

            // back from the start to the start
            let mut sides = Vec::with_capacity(desired);
            let mut t = m;

            while t > 0 {
                let u = previous[t * stride + vertices] as usize;
                let from = (start + u) % m;

                vertices -= counts[first[from] + t - u - 1] as usize;
                sides.push(candidates[from]);
                t = u;
            }

            sides.reverse();
            best = Some(sides);
            limit = total;
        }

        best
    }
}

/// The sides of a hull that are looked at to make a polygon around it: when it has more, the
/// ones that collapsing its edges keeps the longest.
const MAX_SIDES: usize = 64;

/// The smallest convex polygon of at most `desired` vertices that is found around a hull, inside
/// of the bounds when there are some.
///
/// Collapsing the edges of the hull gives a first polygon, and the sides of the hull that it
/// was the cheapest to keep. The smallest polygon with its sides among these is then looked
/// for, which is where collapsing edges one at a time goes wrong when few vertices are left.
pub fn fit_polygon(convex_hull: &[Point], desired: usize, bounds: Option<Bounds>) -> Vec<Point> {
    let mut collapsed = collapse_edges(convex_hull, desired, bounds, MAX_SIDES);
    let kept = collapsed
        .kept
        .take()
        .unwrap_or_else(|| (0..convex_hull.len()).collect());

    let polygon = match bounds {
        Some(_) => or_in_bounding_box(collapsed, convex_hull, desired),
        None => collapsed.points,
    };

    // nothing to choose from, or nothing that can be closed
    if convex_hull.len() <= desired || desired < 3 {
        return polygon;
    }

    let flush = Flush::new(convex_hull, bounds);
    // a polygon has to be smaller by more than rounding errors to be worth changing for
    let limit = (calc_polygon_area(&polygon) - flush.area()) * (1.0 - 1e-9);

    match flush.smallest(&kept, desired, limit) {
        Some(sides) => flush.polygon(&sides),
        None => polygon,
    }
}

/// The sides of a hull that are all tried two by two as the sides of a triangle, when it has no
/// more than that or when no triangle with its three sides on sides of the hull is found.
const MAX_TRIANGLE_SIDES: usize = 12;

/// The smallest triangle that is found around a hull. It is free to leave the image: a triangle
/// around a sprite that fills its frame has to.
///
/// The smallest triangle there is has two of its sides on sides of the hull, and the middle of
/// each of its sides touches the hull. The one with its three sides on sides of the hull is
/// looked for first, then each of its sides is let go of in turn, for the side that touches a
/// vertex of the hull with its middle instead. With few sides, every two of them are tried
/// that way, and the triangle is the smallest there is.
pub fn fit_triangle(convex_hull: &[Point]) -> Vec<Point> {
    let n = convex_hull.len();
    let mut triangle = enclosing_triangle(convex_hull);

    if n < 3 {
        return triangle;
    }

    let kept = |sides: usize| {
        collapse_edges(convex_hull, sides, None, sides)
            .kept
            .unwrap_or_else(|| (0..n).collect())
    };
    let flush = Flush::new(convex_hull, None);
    let mut area = calc_polygon_area(&triangle);
    let mut pairs = Vec::new();

    if let Some(sides) = flush.smallest(&kept(MAX_SIDES), 3, area - flush.area()) {
        triangle = flush.polygon(&sides);
        area = calc_polygon_area(&triangle);
        pairs.extend((0..sides.len()).map(|k| (sides[k], sides[(k + 1) % sides.len()])));
    }

    // a rectangle has no triangle with its sides on three of its own, and the ones of a hull
    // that is close to a rectangle are huge
    if pairs.is_empty() || n <= MAX_TRIANGLE_SIDES {
        let sides = kept(MAX_TRIANGLE_SIDES);

        pairs = sides
            .iter()
            .flat_map(|&i| sides.iter().map(move |&j| (i, j)))
            .filter(|(i, j)| i != j)
            .collect();
    }

    for (i, j) in pairs {
        if let Some((pivoted, smaller)) = flush.pivoted(i, j, area) {
            triangle = pivoted.to_vec();
            area = smaller;
        }
    }

    triangle
}

/// The smallest rectangle around the solid pixels of the rows [from, to), if there are any.
fn get_band(extents: &RowExtents, from: i32, to: i32) -> Option<Band> {
    let mut band: Option<Band> = None;

    for y in from..to {
        let (l, r) = (extents.left[y as usize], extents.right[y as usize]);
        if l == -1 {
            continue;
        }

        match &mut band {
            None => {
                band = Some(Band {
                    top: y,
                    bottom: y + 1,
                    left: l,
                    right: r + 1,
                })
            }
            Some(band) => {
                band.bottom = y + 1;
                band.left = band.left.min(l);
                band.right = band.right.max(r + 1);
            }
        }
    }

    band
}

/// The cuts of the optimal split are picked among this many evenly spaced rows at most. On a
/// sprite with more rows, each cut is then moved to the best row near it, see `refine_cuts`.
/// The cuts of `get_shared_cuts` are picked among as many rows, and are not moved.
const MAX_CUTS: i32 = 256;

/// Covers the solid pixels with rectangles stacked on top of each other.
pub fn get_stacked_bands(extents: &RowExtents, count: usize, split: Split) -> Vec<Band> {
    if let Split::Grid { rows } = split {
        return get_grid_bands(extents, count, rows.unwrap_or((0, extents.left.len())));
    }

    let cuts = get_cuts(extents, count, split, None);
    let mut bands: Vec<Band> = Vec::new();

    for i in 0..cuts.len().saturating_sub(1) {
        let Some(band) = get_band(extents, cuts[i], cuts[i + 1]) else {
            continue;
        };

        match bands.last_mut() {
            Some(previous)
                if previous.bottom == band.top
                    && previous.left == band.left
                    && previous.right == band.right =>
            {
                previous.bottom = band.bottom;
            }
            _ => bands.push(band),
        }
    }

    bands
}

/// Covers the solid pixels of a sprite of a width with quads stacked on top of each other, whose
/// left and right sides lean to follow it. The quads are on the same rows as the rectangles of
/// the uniform and grid splits, and where they are the smallest for the optimal one.
pub fn get_stacked_trapezoids(
    extents: &RowExtents,
    width: usize,
    count: usize,
    split: Split,
) -> Vec<Trapezoid> {
    if let Split::Grid { rows } = split {
        let (first, last) = rows.unwrap_or((0, extents.left.len()));

        return get_quads_at(
            extents,
            width,
            &grid_limits(count, (first, last)),
            QuadShape::Trapezoid,
        );
    }

    get_cuts(extents, count, split, Some(width))
        .windows(2)
        .filter_map(|rows| get_trapezoid(extents, width, rows[0], rows[1], true))
        .collect()
}

/// The rows where the sprite is cut in quads, for the splits that depend on it. The quads lean
/// when they are given the width of the sprite.
fn get_cuts(extents: &RowExtents, count: usize, split: Split, leaning: Option<usize>) -> Vec<i32> {
    let Some(bounds) = get_band(extents, 0, extents.left.len() as i32) else {
        return Vec::new();
    };

    let rows = bounds.bottom - bounds.top;
    let evenly = |cuts: i32| -> Vec<i32> {
        (0..=cuts)
            .map(|i| (bounds.top as f64 + (i as f64 * rows as f64) / cuts as f64).round() as i32)
            .collect()
    };

    let count = (count as i32).min(rows).max(1);

    if split == Split::Uniform {
        return evenly(count);
    }

    let candidates = evenly(rows.min(MAX_CUTS));
    let mut cuts = get_optimal_cuts(extents, &candidates, count as usize, leaning);

    // the best cuts among the candidates may each have a better row next to them
    if rows > MAX_CUTS {
        refine_cuts(
            extents,
            &mut cuts,
            (rows + MAX_CUTS - 1) / MAX_CUTS,
            leaning,
        );
    }

    cuts
}

/// Moves each cut to the row that makes the two quads it is between the smallest, among the rows
/// that are at most `reach` away from it. The other cuts are left where they are meanwhile, so
/// the area can only get smaller.
fn refine_cuts(extents: &RowExtents, cuts: &mut [i32], reach: i32, leaning: Option<usize>) {
    let area = |band: Option<Band>| {
        band.map_or(0.0, |band| {
            ((band.bottom - band.top) as f64) * ((band.right - band.left) as f64)
        })
    };
    // a rectangle with a row more, above or below it
    let with_row = |band: Option<Band>, y: i32| {
        let (l, r) = (extents.left[y as usize], extents.right[y as usize]);

        if l == -1 {
            return band;
        }

        Some(match band {
            None => Band {
                top: y,
                bottom: y + 1,
                left: l,
                right: r + 1,
            },
            Some(band) => Band {
                top: band.top.min(y),
                bottom: band.bottom.max(y + 1),
                left: band.left.min(l),
                right: band.right.max(r + 1),
            },
        })
    };
    let mut totals = Vec::new();

    for _ in 0..2 {
        for i in 1..cuts.len().saturating_sub(1) {
            let (above, below) = (cuts[i - 1], cuts[i + 1]);
            let (first, last) = ((cuts[i] - reach).max(above), (cuts[i] + reach).min(below));

            // the area of the two quads for a cut on each of the rows
            totals.clear();

            match leaning {
                Some(width) => totals.extend((first..=last).map(|row| {
                    [(above, row), (row, below)]
                        .iter()
                        .filter_map(|&(from, to)| get_trapezoid(extents, width, from, to, true))
                        .map(|quad| quad.area())
                        .sum::<f64>()
                })),
                None => {
                    // the one above grows a row at a time on the way down, the one below on
                    // the way back up
                    let mut band = get_band(extents, above, first);

                    for row in first..=last {
                        totals.push(area(band));
                        band = with_row(band, row.min(below - 1));
                    }

                    let mut band = get_band(extents, last, below);

                    for row in (first..=last).rev() {
                        totals[(row - first) as usize] += area(band);
                        band = with_row(band, (row - 1).max(above));
                    }
                }
            }

            // the row it is on unless another one is better
            let mut best = (totals[(cuts[i] - first) as usize], cuts[i]);

            for (row, &total) in (first..).zip(&totals) {
                if total < best.0 {
                    best = (total, row);
                }
            }

            cuts[i] = best.1;
        }
    }
}

/// The rows where to cut every sprite of a flipbook in `count` quads for their total area to be
/// the smallest: one set of cuts for all of them, as the grid split has, but placed where the
/// sprites get wider or narrower instead of at equal heights. A vertex shader can then give a
/// frame its quads with nothing but the left and right of each.
///
/// Returns `count + 1` rows, from the first row that has solid pixels in any of the sprites to
/// the last, to give to `get_quads_at`. Some are the same when there are fewer rows than quads.
pub fn get_shared_cuts(
    sprites: &[RowExtents],
    width: usize,
    count: usize,
    shape: QuadShape,
) -> Vec<i32> {
    let count = count.max(1);
    let Some((first, last)) = solid_rows(sprites) else {
        return vec![0; count + 1];
    };

    let rows = (last - first) as i32;
    let cells = rows.min(MAX_CUTS) as usize;
    let candidates: Vec<i32> = (0..=cells)
        .map(|i| first as i32 + ((i as f64 * rows as f64) / cells as f64).round() as i32)
        .collect();

    // what the quad that is grown has of each sprite so far: its left and right, and its sides
    let mut spans = vec![(i32::MAX, i32::MIN); sprites.len()];
    let mut leans: Vec<(Lean, Lean)> = sprites.iter().map(|_| Default::default()).collect();
    let mut bottom = 0;

    let mut cuts = pick_cuts(&candidates, count, |i, last| {
        if last {
            bottom = candidates[i + 1];
            spans.fill((i32::MAX, i32::MIN));
            leans.iter_mut().for_each(|(on_left, on_right)| {
                on_left.clear();
                on_right.clear();
            });
        }

        let top = candidates[i];
        let mut area = 0.0;

        // the quad is as tall for every sprite, whatever the rows where it has pixels
        for (s, extents) in sprites.iter().enumerate() {
            let (left, right) = &mut spans[s];
            let (on_left, on_right) = &mut leans[s];

            for y in (candidates[i]..candidates[i + 1]).rev() {
                let (l, r) = (extents.left[y as usize], extents.right[y as usize]);

                if l == -1 {
                    continue;
                }

                if shape == QuadShape::Trapezoid {
                    // the first row with pixels is as wide down to the bottom of the quad
                    for row in [if *right < *left { bottom } else { y + 1 }, y + 1, y] {
                        on_left.push(row as i64, l as i64);
                        on_right.push(row as i64, (width as i32 - 1 - r) as i64);
                    }
                }

                *left = (*left).min(l);
                *right = (*right).max(r + 1);
            }

            if *right < *left {
                continue;
            }

            area += match shape {
                QuadShape::Rectangle => ((bottom - top) as f64) * ((*right - *left) as f64),
                QuadShape::Trapezoid => {
                    // and the last row with pixels is as wide up to the top of the quad
                    let (top, bottom) = (top as i64, bottom as i64);
                    let from_left = on_left.ends_up_to(top, bottom);
                    let from_right = on_right.ends_up_to(top, bottom);

                    (bottom - top) as f64
                        * (2.0 * width as f64
                            - from_left.0
                            - from_left.1
                            - from_right.0
                            - from_right.1)
                        / 2.0
                }
            };
        }

        area
    });

    // quads without a row to cover, when there are more of them than rows
    cuts.resize(count + 1, candidates[cells]);
    cuts
}

/// The quads of a sprite of a width between rows that were picked for it: one between each row
/// and the next, as tall as they are apart. The ones without solid pixels have no width.
pub fn get_quads_at(
    extents: &RowExtents,
    width: usize,
    cuts: &[i32],
    shape: QuadShape,
) -> Vec<Trapezoid> {
    cuts.windows(2)
        .map(|rows| {
            let (top, bottom) = (rows[0], rows[1]);
            let quad = match shape {
                QuadShape::Trapezoid => get_trapezoid(extents, width, top, bottom, false),
                QuadShape::Rectangle => get_band(extents, top, bottom).map(|band| {
                    Trapezoid::from(&Band {
                        top,
                        bottom,
                        ..band
                    })
                }),
            };

            quad.unwrap_or(Trapezoid {
                top,
                bottom,
                left: (0.0, 0.0),
                right: (0.0, 0.0),
            })
        })
        .collect()
}

/// One side of a quad that leans, while rows are added above it: the corners of the pixels that
/// it has to stay on the outside of, as how far each is from the border on that side. Only the
/// ones that a straight line can touch are kept, from the bottom one up.
#[derive(Default)]
struct Lean {
    corners: Vec<(i64, i64)>,
    /// The corners that one that is only tried took out
    hidden: Vec<(i64, i64)>,
}

impl Lean {
    fn clear(&mut self) {
        self.corners.clear();
    }

    /// Takes out the corners that a new one above them leaves behind the line: the ones where
    /// the line would turn outwards.
    fn hide(&mut self, row: i64, distance: i64, remember: bool) {
        while let [.., (row1, distance1), (row2, distance2)] = self.corners[..] {
            let turn =
                (distance2 - distance1) * (row - row2) - (row2 - row1) * (distance - distance2);

            if turn > 0 {
                break;
            }
            self.corners.pop();

            if remember {
                self.hidden.push((row2, distance2));
            }
        }
    }

    /// Adds a corner on a row, which is the last one added or above it.
    fn push(&mut self, row: i64, distance: i64) {
        if let Some(&(last, closest)) = self.corners.last() {
            if last == row {
                if distance >= closest {
                    return;
                }
                self.corners.pop();
            }
        }

        self.hide(row, distance, false);
        self.corners.push((row, distance));
    }

    /// The same as `ends` for a side that goes on to a row above the last corner, where it
    /// can't be further from the border than at that corner.
    fn ends_up_to(&mut self, top: i64, bottom: i64) -> (f64, f64) {
        let Some(&(row, distance)) = self.corners.last() else {
            return (0.0, 0.0);
        };

        if row == top {
            return self.ends(top, bottom);
        }

        self.hide(top, distance, true);
        self.corners.push((top, distance));

        let ends = self.ends(top, bottom);

        self.corners.pop();
        while let Some(corner) = self.hidden.pop() {
            self.corners.push(corner);
        }

        ends
    }

    /// How far from the border the side is on the rows `top` and `bottom`: of the lines that
    /// leave every corner inside, the one that is the furthest from the border halfway, which
    /// leaves the least between the border and the corners. It never crosses the border.
    fn ends(&self, top: i64, bottom: i64) -> (f64, f64) {
        let height = (bottom - top) as f64;

        if let [(_, distance)] = self.corners[..] {
            return (distance as f64, distance as f64);
        }

        // the line through the two corners that are around the middle row
        let after = self
            .corners
            .partition_point(|&(row, _)| 2 * row > top + bottom)
            .clamp(1, self.corners.len() - 1);
        let (row1, distance1) = self.corners[after - 1];
        let (row2, distance2) = self.corners[after];
        let slope = (distance2 - distance1) as f64 / (row2 - row1) as f64;

        let at_top = distance1 as f64 + slope * (top - row1) as f64;
        let at_bottom = distance1 as f64 + slope * (bottom - row1) as f64;

        // from the border on one row, as far as the corners let it go on the other
        let from_border = |rows_from: &dyn Fn(i64) -> i64| {
            self.corners
                .iter()
                .filter(|&&(row, _)| rows_from(row) > 0)
                .map(|&(row, distance)| distance as f64 * height / rows_from(row) as f64)
                .fold(f64::INFINITY, f64::min)
        };

        if at_top < 0.0 {
            (0.0, from_border(&|row| row - top))
        } else if at_bottom < 0.0 {
            (from_border(&|row| bottom - row), 0.0)
        } else {
            (at_top, at_bottom)
        }
    }
}

/// The smallest quad with horizontal top and bottom sides around the solid pixels of the rows
/// [from, to) of a sprite of a width, if there are any. It stops at the first and last rows that
/// have some when it is trimmed, and covers the rows it was given otherwise.
fn get_trapezoid(
    extents: &RowExtents,
    width: usize,
    from: i32,
    to: i32,
    trimmed: bool,
) -> Option<Trapezoid> {
    let solid = |y: &i32| extents.left[*y as usize] != -1;
    let first = (from..to).find(solid)?;
    let last = (from..to).rfind(solid)?;
    let (top, bottom) = if trimmed {
        (first, last + 1)
    } else {
        (from, to)
    };

    let mut left = Lean::default();
    let mut right = Lean::default();
    let mut push = |row: i32, y: i32| {
        left.push(row as i64, extents.left[y as usize] as i64);
        right.push(
            row as i64,
            width as i64 - 1 - extents.right[y as usize] as i64,
        );
    };

    // rows without pixels below the last one or above the first are as wide as it is, for the
    // two sides not to cross each other there
    push(bottom, last);

    for y in (first..=last).rev().filter(solid) {
        push(y + 1, y);
        push(y, y);
    }

    push(top, first);

    let left = left.ends(top as i64, bottom as i64);
    let right = right.ends(top as i64, bottom as i64);

    Some(Trapezoid {
        top,
        bottom,
        left,
        right: (width as f64 - right.0, width as f64 - right.1),
    })
}

/// The rows [top, bottom) that have solid pixels in at least one of the sprites, if any has some.
/// A grid over these rows doesn't spend quads on the rows that no frame of a flipbook uses.
pub fn solid_rows(sprites: &[RowExtents]) -> Option<(usize, usize)> {
    let mut rows: Option<(usize, usize)> = None;

    for extents in sprites {
        let Some(first) = extents.left.iter().position(|&left| left != -1) else {
            continue;
        };
        let last = extents.left.iter().rposition(|&left| left != -1).unwrap();

        rows = Some(match rows {
            None => (first, last + 1),
            Some((top, bottom)) => (top.min(first), bottom.max(last + 1)),
        });
    }

    rows
}

/// The rows where the quads of a grid over the rows [top, bottom) start, and where the last ends:
/// they have the same height, to the nearest whole row.
fn grid_limits(count: usize, rows: (usize, usize)) -> Vec<i32> {
    let (first, height) = (rows.0 as f64, (rows.1 - rows.0) as f64);
    let count = count.max(1);

    (0..=count)
        .map(|i| (first + (i as f64 * height) / count as f64).round() as i32)
        .collect()
}

/// Cuts the rows [top, bottom) in rectangles of the same height, to the nearest whole row. There
/// are always `count` of them on the same rows, and the ones without solid pixels have no width.
fn get_grid_bands(extents: &RowExtents, count: usize, rows: (usize, usize)) -> Vec<Band> {
    grid_limits(count, rows)
        .windows(2)
        .map(|limits| {
            let (top, bottom) = (limits[0], limits[1]);

            match get_band(extents, top, bottom) {
                Some(band) => Band {
                    top,
                    bottom,
                    ..band
                },
                None => Band {
                    top,
                    bottom,
                    left: 0,
                    right: 0,
                },
            }
        })
        .collect()
}

/// The stacked quads of a flipbook that are cut on the same rows for every frame, as a table of
/// numbers instead of a geometry.
///
/// Every frame has the same number of strips, on the same rows. All there is to store for a strip
/// of a frame is where it starts and ends horizontally. The file has two versions, and the first
/// is written whenever it can hold what was baked.
///
/// # Version 1, "DSQ1": rectangles of the same height
///
/// The strips share a part of the height of the frame equally between them:
///
/// ```text
/// "DSQ1"            4 bytes
/// columns           u16   the frames of the flipbook, horizontally
/// rows              u16   and vertically
/// frames            u16   the frames stored: columns x rows, or 1 for a geometry that covers them all
/// strips            u16   the strips of a frame
/// bits              u16   4, 8 or 16, the size of the left and right values
/// frame height      u16   the height of a frame in pixels, which top and height are measured in
/// top               u16   the row of the frame where the strips start
/// height            u16   the rows they share
/// left, right       for every strip of every frame, frames going left to right then top to bottom
/// ```
///
/// Strip `i` of `strips` covers the rows of the frame from `top + round(i * height / strips)` to
/// `top + round((i + 1) * height / strips)`, halves rounded up: the strips are whole rows of
/// pixels, one row taller or shorter than each other when the height doesn't divide evenly.
///
/// # Version 2, "DSQ2": any rows, and sides that lean
///
/// The rows where the strips are cut are written out, and a strip has either two values or four:
///
/// ```text
/// "DSQ2"            4 bytes
/// columns           u16
/// rows              u16
/// frames            u16
/// strips            u16
/// bits              u16
/// frame height      u16
/// values            u16   the values of a strip. 2: left, right. 4: left and right on its top
///                         row, then left and right on its bottom row
/// cuts              u16 x (strips + 1)   the row of the frame where each strip starts, then the
///                         row where the last one ends. They never go down
/// values            for every strip of every frame
/// ```
///
/// The first six numbers are where they are in the first version. Strip `i` covers the rows from
/// `cuts[i]` to `cuts[i + 1]`. With four values, the left side of the strip goes straight from
/// its first value on the row `cuts[i]` to its third on the row `cuts[i + 1]`, and the right side
/// from the second to the fourth: the corners of the quad are in the order of the values, top
/// left, top right, bottom left, bottom right.
///
/// # In both
///
/// Numbers are little endian. Divided by `frame height`, rows are fractions of the frame. The
/// values of a strip are fractions of the width of the frame, from 0 to the largest value of
/// their size, rounded outwards so that the strip covers its pixels entirely: a strip whose
/// values are rounded contains the one that was baked. A strip without solid pixels has all its
/// values at 0. No number of the header is over 65535: what doesn't fit is refused, not cut.
///
/// A value of 8 bits is a byte and one of 16 bits is two. Values of 4 bits go two to a byte, the
/// first in its high half: a strip of two values is one byte, which reads as left then right
/// when written in hexadecimal.
pub struct Strips {
    pub columns: u16,
    pub rows: u16,
    pub frames: u16,
    pub strips: u16,
    pub bits: u16,
    pub frame_height: u16,
    /// The row where the first strip starts, `cuts[0]`
    pub top: u16,
    /// The rows that the strips cover together, down to `cuts[strips]`
    pub height: u16,
    /// The values of every strip of every frame: `values` for each, see `sides`
    pub edges: Vec<u16>,
    /// The version of the format: 1 for "DSQ1", 2 for "DSQ2"
    pub version: u16,
    /// The values of a strip: 2 for left and right, 4 for left and right on its top row then on
    /// its bottom row
    pub values: u16,
    /// The row where each strip starts, then the row where the last one ends: `strips + 1` rows.
    /// Worked out from `top` and `height` for the first version, which doesn't store them
    pub cuts: Vec<u16>,
}

const STRIPS_MAGIC: &[u8; 4] = b"DSQ1";
const STRIPS_MAGIC_2: &[u8; 4] = b"DSQ2";

/// The size of the header of the first version of a strips file: the magic and eight numbers.
/// The values start right after it.
pub const STRIPS_HEADER: usize = 4 + 8 * 2;

/// What comes before the cuts in the second version of a strips file: the magic and seven
/// numbers. The values start `(strips + 1) * 2` bytes later.
pub const STRIPS_HEADER_2: usize = 4 + 7 * 2;

/// A number of the header of a strips file, unless it is too large for it.
fn strips_number(value: usize, what: &str) -> Result<u16, String> {
    u16::try_from(value).map_err(|_| {
        format!(
            "{value} {what} don't fit in a strips file, where every number stops at {}",
            u16::MAX
        )
    })
}

impl Strips {
    /// A table without strips yet, once every number was found to fit in the header.
    fn checked(
        frames: &[RowExtents],
        grid: (usize, usize),
        strips: usize,
        bits: u16,
        (version, values): (u16, u16),
    ) -> Result<Strips, String> {
        let Some(first) = frames.first() else {
            return Err("there is no frame to make strips for".into());
        };

        if !matches!(bits, 4 | 8 | 16) {
            return Err(format!("values of {bits} bits are not supported"));
        }

        Ok(Strips {
            columns: strips_number(grid.0, "columns of frames")?,
            rows: strips_number(grid.1, "rows of frames")?,
            frames: strips_number(frames.len(), "frames")?,
            strips: strips_number(strips, "strips")?,
            bits,
            frame_height: strips_number(first.left.len(), "rows of pixels in a frame")?,
            top: 0,
            height: 0,
            edges: Vec::with_capacity(frames.len() * strips * values as usize),
            version,
            values,
            cuts: Vec::new(),
        })
    }

    /// Makes the table of the frames of a flipbook, from the solid span of the rows of each: the
    /// rectangles of the grid split, which the first version of the format holds.
    ///
    /// @param width the width of a frame in pixels
    /// @param range the rows [top, bottom) of a frame that the strips share between them
    pub fn new(
        frames: &[RowExtents],
        width: usize,
        columns: usize,
        rows: usize,
        strips: usize,
        bits: u16,
        range: (usize, usize),
    ) -> Result<Strips, String> {
        let strips = strips.max(1);
        let mut table = Strips::checked(frames, (columns, rows), strips, bits, (1, 2))?;

        let max = (1u64 << bits) - 1;
        let width = width as u64;
        let height = table.frame_height as usize;
        let top = range.0.min(height);
        let bottom = range.1.clamp(top, height);

        // the same quads as the geometry of the grid split
        for band in frames
            .iter()
            .flat_map(|extents| get_grid_bands(extents, strips, (top, bottom)))
        {
            if band.right > band.left {
                table.edges.push((band.left as u64 * max / width) as u16);
                table
                    .edges
                    .push((band.right as u64 * max).div_ceil(width) as u16);
            } else {
                table.edges.extend_from_slice(&[0, 0]);
            }
        }

        table.top = top as u16;
        table.height = (bottom - top) as u16;
        table.cuts = (0..=strips).map(|i| table.limit(i) as u16).collect();

        Ok(table)
    }

    /// Makes the table of the frames of a flipbook that are cut on the given rows, as
    /// `get_shared_cuts` picks them, with quads of either shape: what takes the second version of
    /// the format. The quads are the ones of `get_quads_at`.
    ///
    /// @param width the width of a frame in pixels
    /// @param cuts the row where each strip starts, then the row where the last one ends
    pub fn with_cuts(
        frames: &[RowExtents],
        width: usize,
        columns: usize,
        rows: usize,
        bits: u16,
        cuts: &[i32],
        shape: QuadShape,
    ) -> Result<Strips, String> {
        let values = match shape {
            QuadShape::Rectangle => 2,
            QuadShape::Trapezoid => 4,
        };
        let strips = cuts.len().saturating_sub(1);
        let mut table = Strips::checked(frames, (columns, rows), strips, bits, (2, values))?;

        let in_order = cuts.windows(2).all(|rows| rows[0] <= rows[1]);
        let (Some(&first), Some(&last)) = (cuts.first(), cuts.last()) else {
            return Err("there is no row to cut the strips on".into());
        };

        if strips == 0 || !in_order || first < 0 || last > table.frame_height as i32 {
            return Err(format!(
                "strips can't be cut on the rows {cuts:?} of a frame of {} rows: they go from \
                 a row of the frame down to another",
                table.frame_height
            ));
        }

        let max = ((1u64 << bits) - 1) as f64;
        let width = width as f64;
        // outwards, and never out of the frame. Multiplied first: a side that is on a whole
        // pixel gets the same value as in the first version, where the numbers are whole
        let before = |x: f64| (x * max / width).floor().clamp(0.0, max) as u16;
        let after = |x: f64| (x * max / width).ceil().clamp(0.0, max) as u16;

        for quad in frames
            .iter()
            .flat_map(|extents| get_quads_at(extents, width as usize, cuts, shape))
        {
            table
                .edges
                .extend_from_slice(&[before(quad.left.0), after(quad.right.0)]);

            if values == 4 {
                table
                    .edges
                    .extend_from_slice(&[before(quad.left.1), after(quad.right.1)]);
            }
        }

        table.top = first as u16;
        table.height = (last - first) as u16;
        table.cuts = cuts.iter().map(|&row| row as u16).collect();

        Ok(table)
    }

    /// The rows where strips of the same height over the rows [top, bottom) are cut, to the
    /// nearest whole row: what the first version of the format works out from `top` and `height`,
    /// to give to `with_cuts` for the quads that the first version can't hold.
    pub fn grid_cuts(strips: usize, range: (usize, usize)) -> Vec<i32> {
        grid_limits(strips, range)
    }

    /// The rows of the frame where strip `i` starts, or where the last one ends for `i = strips`.
    pub fn limit(&self, i: usize) -> usize {
        if self.version >= 2 {
            let last = self.cuts.len().saturating_sub(1);

            return self.cuts.get(i.min(last)).map_or(0, |&row| row as usize);
        }

        let strips = self.strips.max(1) as usize;

        // to the nearest whole row, halves up
        self.top as usize + (2 * i * self.height as usize + strips) / (2 * strips)
    }

    /// Where the left and right sides of a strip of a frame are, as fractions of the width of
    /// the frame: left then right on the top row of the strip, left then right on its bottom
    /// row. The two pairs are the same for a strip of two values.
    pub fn sides(&self, frame: usize, strip: usize) -> [f64; 4] {
        let max = ((1u32 << self.bits) - 1) as f64;
        let values = self.values as usize;
        let edges = &self.edges[(frame * self.strips as usize + strip) * values..][..values];
        let at = |i: usize| edges[i % values] as f64 / max;

        [at(0), at(1), at(2), at(3)]
    }

    /// The part of the frames that the strips cover, from 0 to 1.
    pub fn coverage(&self) -> f64 {
        let strips = self.strips as usize;

        let covered: f64 = (0..self.frames as usize * strips)
            .map(|n| {
                let rows = self.limit(n % strips + 1) - self.limit(n % strips);
                let [left, right, left_below, right_below] = self.sides(n / strips, n % strips);

                rows as f64 * ((right - left) + (right_below - left_below)) / 2.0
            })
            .sum();

        covered / self.frame_height.max(1) as f64 / self.frames.max(1) as f64
    }

    /// The contents of the file: "DSQ1" or "DSQ2" according to `version`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut header = vec![
            self.columns,
            self.rows,
            self.frames,
            self.strips,
            self.bits,
            self.frame_height,
        ];
        let mut bytes = if self.version >= 2 {
            header.push(self.values);
            header.extend_from_slice(&self.cuts);
            STRIPS_MAGIC_2.to_vec()
        } else {
            header.extend_from_slice(&[self.top, self.height]);
            STRIPS_MAGIC.to_vec()
        };

        for value in header {
            bytes.extend_from_slice(&value.to_le_bytes());
        }

        match self.bits {
            // two to a byte, the first in the high half. A strip has 2 or 4 values: never an odd one
            4 => bytes.extend(
                self.edges
                    .chunks(2)
                    .map(|pair| (pair[0] << 4 | pair.get(1).copied().unwrap_or(0)) as u8),
            ),
            8 => bytes.extend(self.edges.iter().map(|&edge| edge as u8)),
            _ => bytes.extend(self.edges.iter().flat_map(|edge| edge.to_le_bytes())),
        }

        bytes
    }

    /// Reads a file of either version.
    pub fn from_bytes(bytes: &[u8]) -> Result<Strips, String> {
        let version = match bytes.get(..4) {
            Some(magic) if magic == STRIPS_MAGIC && bytes.len() >= STRIPS_HEADER => 1,
            Some(magic) if magic == STRIPS_MAGIC_2 && bytes.len() >= STRIPS_HEADER_2 => 2,
            _ => return Err("not a strips file".into()),
        };

        let numbers = |bytes: &[u8]| -> Vec<u16> {
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| u16::from_le_bytes(pair))
                .collect()
        };
        let header = numbers(&bytes[4..STRIPS_HEADER_2]);
        let (columns, rows, frames, strips, bits) =
            (header[0], header[1], header[2], header[3], header[4]);
        let frame_height = header[5];

        // where the values start, how many a strip has and the rows it is cut on
        let (start, values, cuts) = if version == 2 {
            let values = header[6];
            let start = STRIPS_HEADER_2 + (strips as usize + 1) * 2;

            if values != 2 && values != 4 {
                return Err(format!("strips of {values} values are not supported"));
            }
            if strips == 0 || bytes.len() < start {
                return Err("the file doesn't have the rows where its strips are cut".into());
            }

            let cuts = numbers(&bytes[STRIPS_HEADER_2..start]);

            if cuts.windows(2).any(|rows| rows[0] > rows[1]) || cuts[cuts.len() - 1] > frame_height
            {
                return Err(
                    "the rows where the strips are cut are not rows of the frame, \
                            from its top to its bottom"
                        .into(),
                );
            }

            (start, values, cuts)
        } else {
            (STRIPS_HEADER, 2, Vec::new())
        };

        let edges: Vec<u16> = match bits {
            4 => bytes[start..]
                .iter()
                .flat_map(|&b| [(b >> 4) as u16, (b & 15) as u16])
                .collect(),
            8 => bytes[start..].iter().map(|&b| b as u16).collect(),
            16 => numbers(&bytes[start..]),
            _ => return Err(format!("values of {bits} bits are not supported")),
        };

        if edges.len() != frames as usize * strips as usize * values as usize
            || edges.len() * bits as usize != (bytes.len() - start) * 8
        {
            return Err(format!(
                "the file doesn't have {} values for every strip of every frame",
                if values == 4 { "four" } else { "two" }
            ));
        }

        let mut table = Strips {
            columns,
            rows,
            frames,
            strips,
            bits,
            frame_height,
            top: 0,
            height: 0,
            edges,
            version,
            values,
            cuts,
        };

        if version == 2 {
            table.top = table.cuts[0];
            table.height = table.cuts[table.cuts.len() - 1] - table.top;
        } else {
            (table.top, table.height) = (numbers(&bytes[16..18])[0], numbers(&bytes[18..20])[0]);

            if table.top as usize + table.height as usize > frame_height as usize {
                return Err("the strips go past the bottom of the frame".into());
            }

            table.cuts = (0..=strips as usize)
                .map(|i| table.limit(i) as u16)
                .collect();
        }

        Ok(table)
    }
}

/// Picks the cuts that give the quads with the smallest total area. The quads are rectangles, or
/// lean when they are given the width of the sprite.
fn get_optimal_cuts(
    extents: &RowExtents,
    candidates: &[i32],
    count: usize,
    leaning: Option<usize>,
) -> Vec<i32> {
    let cells = candidates.len() - 1;
    let cell_bands: Vec<Option<Band>> = (0..cells)
        .map(|c| get_band(extents, candidates[c], candidates[c + 1]))
        .collect();

    let mut area = 0.0;
    let mut bottom = 0;
    let mut left = i32::MAX;
    let mut right = i32::MIN;

    let Some(width) = leaning else {
        return pick_cuts(candidates, count, |i, last| {
            if last {
                (area, left, right) = (0.0, i32::MAX, i32::MIN);
            }

            if let Some(cell) = cell_bands[i] {
                if right < left {
                    bottom = cell.bottom;
                }

                left = left.min(cell.left);
                right = right.max(cell.right);
                area = ((bottom - cell.top) as f64) * ((right - left) as f64);
            }

            area
        });
    };

    let (mut on_left, mut on_right) = (Lean::default(), Lean::default());

    pick_cuts(candidates, count, |i, last| {
        if last {
            area = 0.0;
            on_left.clear();
            on_right.clear();
        }

        if let Some(cell) = cell_bands[i] {
            if on_left.corners.is_empty() {
                bottom = cell.bottom;
            }

            // the corners of the rows of the cell, from its last one up
            for y in (cell.top..cell.bottom).rev() {
                let (l, r) = (extents.left[y as usize], extents.right[y as usize]);

                if l == -1 {
                    continue;
                }
                for row in [y + 1, y] {
                    on_left.push(row as i64, l as i64);
                    on_right.push(row as i64, (width as i32 - 1 - r) as i64);
                }
            }

            let (top, bottom) = (cell.top as i64, bottom as i64);
            let (from_left, from_right) = (on_left.ends(top, bottom), on_right.ends(top, bottom));

            area = (bottom - top) as f64
                * (2.0 * width as f64 - from_left.0 - from_left.1 - from_right.0 - from_right.1)
                / 2.0;
        }

        area
    })
}

/// Picks the rows to cut on among candidates, for the quads between them to have the smallest
/// total area, by dynamic programming over the position of the last cut. There are as many quads
/// as asked for, or one between every two candidates when that is fewer.
///
/// `grow` gives the area of the quad that starts at a candidate. It is called for the last
/// quad that ends at each candidate, then for the same quad started one candidate higher every
/// time, so that the area can be worked out from the one before.
fn pick_cuts(
    candidates: &[i32],
    count: usize,
    mut grow: impl FnMut(usize, bool) -> f64,
) -> Vec<i32> {
    let cells = candidates.len() - 1;
    let count = count.min(cells);

    let stride = cells + 1;
    let mut best = vec![f64::INFINITY; (count + 1) * stride];
    let mut last_cut = vec![0usize; (count + 1) * stride];

    best[0] = 0.0;

    for j in 1..=cells {
        // grow a quad upwards from cell j, and try it as the last quad of every stack
        for i in (0..j).rev() {
            let area = grow(i, i == j - 1);

            for k in 1..=count {
                let total = best[(k - 1) * stride + i] + area;

                if total < best[k * stride + j] {
                    best[k * stride + j] = total;
                    last_cut[k * stride + j] = i;
                }
            }
        }
    }

    let mut cuts = vec![candidates[cells]];
    let mut j = cells;

    for k in (1..=count).rev() {
        j = last_cut[k * stride + j];
        cuts.push(candidates[j]);
    }

    cuts.reverse();
    cuts
}

/// What to generate for a sprite.
#[derive(Clone, Copy)]
pub struct Settings {
    /// What is measured in a pixel to tell if it is solid
    pub filter: Filter,
    /// A pixel is solid when what the filter measures, from 0 to 1, is over this
    pub threshold: f64,
    /// A color that is never solid, for images that use one instead of transparency. How close
    /// to it a pixel has to be is the threshold as well
    pub transparent_color: Option<[u8; 3]>,
    /// The shape of the geometry: a convex polygon or stacked quads
    pub algorithm: Algorithm,
    /// Keeps the convex polygon inside the sprite, so that it can't show what is next to it.
    /// A triangle can leave it all the same
    pub stay_inside: bool,
    /// The pixels left around the solid pixels of the sprite, see `pad_extents`
    pub padding: usize,
    /// The shape of the quads of the stacked quads
    pub quad_shape: QuadShape,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            filter: Filter::Alpha,
            threshold: 0.01,
            transparent_color: None,
            algorithm: Algorithm::ConvexHull { vertices: 8 },
            stay_inside: true,
            padding: 0,
            quad_shape: QuadShape::Rectangle,
        }
    }
}

/// Generates the geometry of a slice of an image, with positions in [-0.5, 0.5] and uvs in the atlas.
pub fn bake(
    pixels: &Pixels,
    settings: Settings,
    slices: (usize, usize),
    indices: (usize, usize),
) -> Geometry {
    let extents = scan_row_extents(pixels, &settings);
    let extents = pad_extents(&extents, pixels.width, settings.padding);
    let frame = (pixels.width as f64, pixels.height as f64);

    bake_extents(&extents, pixels.width, settings, frame, slices, indices)
}

/// Extends the solid span of every row by a number of pixels in every direction, without leaving
/// the image. What is made from the result keeps that margin around the sprite, for what shows
/// around its solid pixels once it is drawn: the soft edge that texture filtering and smaller
/// mipmaps add. The pixels under the threshold are not all within it: the threshold is what
/// keeps those.
pub fn pad_extents(extents: &RowExtents, width: usize, padding: usize) -> RowExtents {
    let rows = extents.left.len();
    let mut padded = RowExtents {
        left: vec![-1; rows],
        right: vec![-1; rows],
    };

    for y in 0..rows {
        let mut l = i32::MAX;
        let mut r = i32::MIN;

        // a row reaches as far as the rows that are close enough above and below it
        for near in y.saturating_sub(padding)..=(y + padding).min(rows - 1) {
            if extents.left[near] == -1 {
                continue;
            }
            l = l.min(extents.left[near]);
            r = r.max(extents.right[near]);
        }

        if r >= l {
            padded.left[y] = (l - padding as i32).max(0);
            padded.right[y] = (r + padding as i32).min(width as i32 - 1);
        }
    }

    padded
}

/// Widens the solid span of every row to include the span of the same row of another sprite.
/// The geometry of the result covers both, which is how one geometry is made for a whole flipbook.
pub fn merge_extents(extents: &mut RowExtents, other: &RowExtents) {
    for y in 0..extents.left.len() {
        if other.left[y] == -1 {
            continue;
        }

        if extents.left[y] == -1 {
            extents.left[y] = other.left[y];
            extents.right[y] = other.right[y];
        } else {
            extents.left[y] = extents.left[y].min(other.left[y]);
            extents.right[y] = extents.right[y].max(other.right[y]);
        }
    }
}

/// Generates the geometry of a sprite from the solid span of its rows.
pub fn bake_extents(
    extents: &RowExtents,
    width: usize,
    settings: Settings,
    frame: (f64, f64),
    slices: (usize, usize),
    indices: (usize, usize),
) -> Geometry {
    let Settings {
        algorithm,
        stay_inside,
        quad_shape,
        ..
    } = settings;
    let sprite_width = width;
    // the pixels that were scanned, which the polygon stays in. They are a part of the frame
    // that positions are a fraction of: the two have the same size unless the frame is not a
    // whole number of pixels
    let bounds = Bounds {
        width: width as f64,
        height: extents.left.len() as f64,
    };

    let (points, area, index): (Vec<Point>, f64, Vec<u32>) = match algorithm {
        Algorithm::ConvexHull { vertices } => {
            let hull = hull_of_rows(extents);
            let simplified = if vertices <= 3 {
                // a polygon can't be simplified this far: the triangle is made on its own
                fit_triangle(&hull)
            } else {
                fit_polygon(&hull, vertices, stay_inside.then_some(bounds))
            };
            let area = calc_polygon_area(&simplified);

            // which way the polygon turns once y points up, for its triangles to face the camera
            let turn: f64 = (0..simplified.len())
                .map(|i| {
                    let (a, b) = (simplified[i], simplified[(i + 1) % simplified.len()]);
                    cross(a.x, a.y, b.x, b.y)
                })
                .sum();

            // a convex polygon is triangulated as a fan
            let mut index = Vec::with_capacity(simplified.len().saturating_sub(2) * 3);
            for i in 1..simplified.len().saturating_sub(1) {
                let (second, third) = (i as u32, i as u32 + 1);
                index.extend_from_slice(&if turn < 0.0 {
                    [0, second, third]
                } else {
                    [0, third, second]
                });
            }

            (simplified, area, index)
        }
        Algorithm::StackedQuads { quads, split } => {
            let bands = match quad_shape {
                QuadShape::Trapezoid => get_stacked_trapezoids(extents, sprite_width, quads, split),
                QuadShape::Rectangle => get_stacked_bands(extents, quads, split)
                    .iter()
                    .map(Trapezoid::from)
                    .collect(),
            };

            quads_mesh(&bands)
        }
    };

    to_geometry(&points, area, index, frame, slices, indices)
}

/// The vertices of stacked quads, four for each, their area and their triangles.
fn quads_mesh(quads: &[Trapezoid]) -> (Vec<Point>, f64, Vec<u32>) {
    let mut points = Vec::with_capacity(quads.len() * 4);
    let mut index = Vec::with_capacity(quads.len() * 6);
    let mut area = 0.0;

    for quad in quads {
        let i = points.len() as u32;
        let (top, bottom) = (quad.top as f64, quad.bottom as f64);

        points.extend_from_slice(&[
            Point {
                x: quad.left.0,
                y: top,
            },
            Point {
                x: quad.right.0,
                y: top,
            },
            Point {
                x: quad.left.1,
                y: bottom,
            },
            Point {
                x: quad.right.1,
                y: bottom,
            },
        ]);
        index.extend_from_slice(&[i, i + 2, i + 3, i, i + 3, i + 1]);
        area += quad.area();
    }

    (points, area, index)
}

/// Generates the geometry of quads that were made on their own, as `get_quads_at` does it for
/// the frames of a flipbook that are all cut on the same rows.
pub fn bake_quads(
    quads: &[Trapezoid],
    frame: (f64, f64),
    slices: (usize, usize),
    indices: (usize, usize),
) -> Geometry {
    let (points, area, index) = quads_mesh(quads);

    to_geometry(&points, area, index, frame, slices, indices)
}

/// The buffers of a geometry from its vertices in pixels: positions as fractions of the frame,
/// and uvs in the atlas.
fn to_geometry(
    points: &[Point],
    area: f64,
    index: Vec<u32>,
    frame: (f64, f64),
    slices: (usize, usize),
    indices: (usize, usize),
) -> Geometry {
    let (width, height) = frame;
    let mut positions = Vec::with_capacity(points.len() * 3);
    let mut uv = Vec::with_capacity(points.len() * 2);

    for p in points {
        // the positions are stored as 32 bit floats, and the uvs are calculated from the stored values
        let x = ((p.x - width / 2.0) / width) as f32;
        let y = (-1.0 * ((p.y - height / 2.0) / height)) as f32;

        positions.extend_from_slice(&[x, y, 0.0]);

        let u = (x as f64 + 0.5) / slices.0 as f64 + (1.0 / slices.0 as f64) * indices.0 as f64;
        let v = (y as f64 + 0.5) / slices.1 as f64 + 1.0
            - (1.0 / slices.1 as f64) * (indices.1 as f64 + 1.0);

        uv.extend_from_slice(&[u as f32, v as f32]);
    }

    Geometry {
        positions,
        uv,
        index,
        area_reduction: 1.0 - area / (width * height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic random number generator.
    fn random(seed: &mut u32) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed
    }

    /// An image from rows of text, where `#` is a solid pixel.
    fn image(rows: &[&str]) -> (Vec<u8>, usize, usize) {
        let data = rows
            .iter()
            .flat_map(|row| row.bytes())
            .flat_map(|c| [0, 0, 0, if c == b'#' { 255 } else { 0 }])
            .collect();
        (data, rows[0].len(), rows.len())
    }

    fn settings(algorithm: Algorithm) -> Settings {
        Settings {
            threshold: 0.5,
            algorithm,
            ..Settings::default()
        }
    }

    #[test]
    fn stacked_quads_follow_the_width_of_the_sprite() {
        let (data, width, height) = image(&[
            "........", "..####..", "########", "########", "...##...", "...##...", "...##...",
            "........",
        ]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let geometry = bake(
            &pixels,
            settings(Algorithm::StackedQuads {
                quads: 2,
                split: Split::Optimal,
            }),
            (1, 1),
            (0, 0),
        );

        // the same sprite and expectations as the test of the TypeScript package
        #[rustfmt::skip]
        assert_eq!(geometry.positions, [
            -0.5, 0.375, 0.0,   0.5, 0.375, 0.0,   -0.5, 0.0, 0.0,   0.5, 0.0, 0.0,
            -0.125, 0.0, 0.0,   0.125, 0.0, 0.0,   -0.125, -0.375, 0.0,   0.125, -0.375, 0.0,
        ]);
        assert_eq!(geometry.index, [0, 2, 3, 0, 3, 1, 4, 6, 7, 4, 7, 5]);
        assert_eq!(geometry.area_reduction, 1.0 - 30.0 / 64.0);
    }

    #[test]
    fn the_polygon_only_leaves_the_sprite_when_it_is_allowed_to() {
        let (data, width, height) = image(&[
            "...##...", "..####..", ".######.", "########", "########", ".######.", "..####..",
            "...##...",
        ]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let algorithm = Algorithm::ConvexHull { vertices: 4 };

        let inside = bake(&pixels, settings(algorithm), (1, 1), (0, 0));
        let outside = bake(
            &pixels,
            Settings {
                stay_inside: false,
                ..settings(algorithm)
            },
            (1, 1),
            (0, 0),
        );

        assert!(inside.positions.iter().all(|v| v.abs() <= 0.5));
        assert!(outside.positions.iter().any(|v| v.abs() > 0.5));
        assert!(outside.area_reduction > inside.area_reduction);
    }

    #[test]
    fn the_grid_always_has_the_same_quads() {
        let (data, width, height) = image(&["....", "....", "....", "....", ".##.", "####"]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let extents = scan_row_extents_alpha(&pixels, 128);

        assert_eq!(
            get_stacked_bands(&extents, 3, Split::Grid { rows: None }),
            [
                Band {
                    top: 0,
                    bottom: 2,
                    left: 0,
                    right: 0
                },
                Band {
                    top: 2,
                    bottom: 4,
                    left: 0,
                    right: 0
                },
                Band {
                    top: 4,
                    bottom: 6,
                    left: 0,
                    right: 4
                },
            ]
        );

        // over the rows that have pixels, no quad is left without any
        assert_eq!(solid_rows(&[extents.clone()]), Some((4, 6)));
        assert_eq!(
            get_stacked_bands(&extents, 2, Split::Grid { rows: Some((4, 6)) }),
            [
                Band {
                    top: 4,
                    bottom: 5,
                    left: 1,
                    right: 3
                },
                Band {
                    top: 5,
                    bottom: 6,
                    left: 0,
                    right: 4
                },
            ]
        );
    }

    #[test]
    fn the_solid_rows_are_the_ones_of_any_sprite() {
        let (data, width, height) = image(&[
            "........", "##......", "......##", "........", "...#....", "........",
        ]);
        let frame = |x| {
            scan_row_extents_alpha(
                &Pixels {
                    data: &data,
                    stride: width,
                    x,
                    y: 0,
                    width: 4,
                    height,
                },
                128,
            )
        };

        assert_eq!(solid_rows(&[frame(0)]), Some((1, 5)));
        assert_eq!(solid_rows(&[frame(4)]), Some((2, 3)));
        assert_eq!(solid_rows(&[frame(0), frame(4)]), Some((1, 5)));

        let (data, width, height) = image(&["....", "...."]);
        let empty = scan_row_extents_alpha(
            &Pixels {
                data: &data,
                stride: width,
                x: 0,
                y: 0,
                width,
                height,
            },
            128,
        );

        assert_eq!(solid_rows(&[empty]), None);
    }

    #[test]
    fn strips_are_stored_and_read_back() {
        let (data, width, height) = image(&["#......#", "#......#", "#......#", "#......#"]);
        let frames: Vec<RowExtents> = [0, 4]
            .map(|x| {
                scan_row_extents_alpha(
                    &Pixels {
                        data: &data,
                        stride: width,
                        x,
                        y: 0,
                        width: 4,
                        height,
                    },
                    128,
                )
            })
            .into();

        for bits in [4, 8, 16] {
            let strips = Strips::new(&frames, 4, 2, 1, 2, bits, (0, height)).unwrap();
            let bytes = strips.to_bytes();

            assert_eq!(&bytes[..4], b"DSQ1");
            assert_eq!(bytes.len(), STRIPS_HEADER + 2 * 2 * 2 * bits as usize / 8);

            let read = Strips::from_bytes(&bytes).unwrap();
            assert_eq!(
                (read.columns, read.rows, read.frames, read.strips, read.bits),
                (2, 1, 2, 2, bits)
            );
            assert_eq!((read.frame_height, read.top, read.height), (4, 0, 4));
            assert_eq!((read.version, read.values), (1, 2));
            // the rows that the first version leaves to its reader to work out
            assert_eq!(read.cuts, [0, 2, 4]);
            assert_eq!(read.edges, strips.edges);
        }

        // a quarter of the width doesn't fall on one of 255 values: the edges go outwards
        let strips = Strips::new(&frames, 4, 2, 1, 2, 8, (0, height)).unwrap();

        assert_eq!(strips.edges, [0, 64, 0, 64, 191, 255, 191, 255]);
        assert_eq!(strips.coverage(), 64.0 / 255.0);
        assert_eq!(strips.sides(1, 0), [191.0 / 255.0, 1.0, 191.0 / 255.0, 1.0]);
        assert!(Strips::from_bytes(b"nope").is_err());
        assert!(Strips::from_bytes(b"DSQ3 and then some more bytes").is_err());
    }

    #[test]
    fn strips_of_the_second_version_are_stored_and_read_back() {
        // a frame of 8x4 whose sprite gets wider by 2 pixels a row, on the left side only
        let frames = [RowExtents {
            left: vec![7, 6, 4, 2],
            right: vec![7, 7, 7, 7],
        }];

        for bits in [4u16, 8, 16] {
            let size = bits as usize;
            let max = ((1u32 << bits) - 1) as f64;

            // rows that are not at the same height, as rectangles: two values for each strip
            let strips =
                Strips::with_cuts(&frames, 8, 1, 1, bits, &[0, 1, 4], QuadShape::Rectangle)
                    .unwrap();
            let bytes = strips.to_bytes();

            assert_eq!(&bytes[..4], b"DSQ2");
            // the magic and 7 numbers, then 3 rows, then 2 strips of 2 values
            assert_eq!(bytes.len(), STRIPS_HEADER_2 + 3 * 2 + 2 * 2 * size / 8);
            // values: 2, then the rows
            assert_eq!(bytes[16..24], [2, 0, 0, 0, 1, 0, 4, 0]);

            let read = Strips::from_bytes(&bytes).unwrap();

            assert_eq!((read.version, read.values, read.strips), (2, 2, 2));
            assert_eq!((read.frame_height, read.top, read.height), (4, 0, 4));
            assert_eq!(read.cuts, [0, 1, 4]);
            assert_eq!(read.edges, strips.edges);
            assert_eq!((read.limit(0), read.limit(1), read.limit(2)), (0, 1, 4));
            // the first strip around the pixel of the first row, the second as wide as the
            // widest of its rows
            let quarter = (2.0 * max / 8.0).floor() / max;

            assert_eq!(read.sides(0, 0)[0], (7.0 * max / 8.0).floor() / max);
            assert_eq!(read.sides(0, 1), [quarter, 1.0, quarter, 1.0]);
            // 1 pixel of 1 row and 6 pixels of 3 rows, out of 32
            assert!((read.coverage() - 19.0 / 32.0).abs() <= 1.0 / max);

            // the same rows with sides that lean: four values for each strip
            let strips =
                Strips::with_cuts(&frames, 8, 1, 1, bits, &[0, 1, 4], QuadShape::Trapezoid)
                    .unwrap();
            let bytes = strips.to_bytes();

            assert_eq!(bytes.len(), STRIPS_HEADER_2 + 3 * 2 + 2 * 4 * size / 8);
            assert_eq!(bytes[16..18], [4, 0]);

            let read = Strips::from_bytes(&bytes).unwrap();

            assert_eq!((read.version, read.values), (2, 4));
            assert_eq!(read.edges, strips.edges);

            // the quads that the geometry has, each side moved outwards by less than a value
            let quads = get_quads_at(&frames[0], 8, &[0, 1, 4], QuadShape::Trapezoid);

            for (strip, quad) in quads.iter().enumerate() {
                let [left, right, left_below, right_below] = read.sides(0, strip);
                let near = |stored: f64, pixels: f64, outwards: f64| {
                    let moved = (stored - pixels / 8.0) * outwards;
                    (-1e-9..1.0 / max).contains(&moved)
                };

                assert!(near(left, quad.left.0, -1.0), "{bits} bits, strip {strip}");
                assert!(near(right, quad.right.0, 1.0), "{bits} bits, strip {strip}");
                assert!(near(left_below, quad.left.1, -1.0));
                assert!(near(right_below, quad.right.1, 1.0));
            }

            // the lower strip leans along the stairs of the sprite, 2 pixels a row: from 6
            // pixels on its top row to the border on its bottom row, where the rectangle is
            // 6 pixels wide all the way
            let [left, _, left_below, _] = read.sides(0, 1);
            assert!((left - 0.75).abs() <= 1.0 / max && left_below == 0.0);
            assert!((read.coverage() - 16.0 / 32.0).abs() <= 1.0 / max);
        }
    }

    #[test]
    fn strips_refuse_what_does_not_fit_in_their_numbers() {
        let frame = |rows: usize| RowExtents {
            left: vec![0; rows],
            right: vec![0; rows],
        };
        let message = |result: Result<Strips, String>| result.err().unwrap_or_default();

        // 65536 frames, where the count of a file stops at 65535
        let frames = vec![frame(1); 65536];

        assert!(message(Strips::new(&frames, 1, 256, 256, 1, 8, (0, 1))).contains("65536 frames"));
        assert!(message(Strips::with_cuts(
            &frames,
            1,
            256,
            256,
            8,
            &[0, 1],
            QuadShape::Rectangle
        ))
        .contains("65536 frames"));
        assert!(Strips::new(&frames[..65535], 1, 65535, 1, 1, 8, (0, 1)).is_ok());

        // and the same for every other number of the header
        let one = [frame(4)];

        assert!(message(Strips::new(&one, 1, 65536, 1, 1, 8, (0, 4))).contains("columns"));
        assert!(message(Strips::new(&one, 1, 1, 65536, 1, 8, (0, 4))).contains("rows of frames"));
        assert!(message(Strips::new(&one, 1, 1, 1, 65536, 8, (0, 4))).contains("65536 strips"));
        assert!(message(Strips::new(&[frame(65536)], 1, 1, 1, 1, 8, (0, 4)))
            .contains("65536 rows of pixels"));
        assert!(message(Strips::new(&one, 1, 1, 1, 1, 12, (0, 4))).contains("12 bits"));
        assert!(message(Strips::new(&[], 1, 1, 1, 1, 8, (0, 4))).contains("no frame"));

        // rows that are not rows of the frame, from its top to its bottom
        for cuts in [&[][..], &[2], &[3, 1], &[0, 5], &[-1, 4]] {
            assert!(
                Strips::with_cuts(&one, 1, 1, 1, 8, cuts, QuadShape::Rectangle).is_err(),
                "{cuts:?}"
            );
        }

        // and a file that says something else than what it has
        let bytes = Strips::with_cuts(&one, 1, 1, 1, 8, &[0, 2, 4], QuadShape::Trapezoid)
            .unwrap()
            .to_bytes();
        let with = |at: usize, value: u8| {
            let mut bytes = bytes.clone();
            bytes[at] = value;
            Strips::from_bytes(&bytes).is_err()
        };

        assert!(Strips::from_bytes(&bytes).is_ok());
        assert!(Strips::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        assert!(Strips::from_bytes(&bytes[..20]).is_err());
        // 3 values per strip, rows that go up, rows past the bottom of the frame, 3 strips
        assert!(with(16, 3) && with(20, 5) && with(22, 5) && with(10, 3));
    }

    /// Rebuilds the strips the way a reader of the file would, and looks for a solid pixel that
    /// they don't cover entirely.
    fn first_uncovered_pixel(
        strips: &Strips,
        frames: &[RowExtents],
        width: usize,
    ) -> Option<(usize, usize, usize)> {
        let count = strips.strips as usize;
        assert_eq!(strips.frame_height as usize, frames[0].left.len());

        for (f, extents) in frames.iter().enumerate() {
            for y in 0..extents.left.len() {
                if extents.left[y] == -1 {
                    continue;
                }

                let mut covered_from = f64::INFINITY;
                let mut covered_to = f64::NEG_INFINITY;

                for i in 0..count {
                    let limit = |i: usize| strips.limit(i) as f64;
                    let (top, bottom) = (limit(i), limit(i + 1));

                    // strips that only touch the row by a rounding error don't count
                    if bottom <= y as f64 + 1e-9 || top >= y as f64 + 1.0 - 1e-9 {
                        continue;
                    }

                    // a side goes straight from its place on the top row of the strip to the
                    // one on its bottom row: the pixels of the row are inside of it when their
                    // corners are, on the line above the row and on the line below
                    let sides = strips.sides(f, i).map(|side| side * width as f64);

                    for line in [y as f64, y as f64 + 1.0] {
                        let down = (line - top) / (bottom - top);
                        let left = sides[0] + (sides[2] - sides[0]) * down;
                        let right = sides[1] + (sides[3] - sides[1]) * down;

                        if left > extents.left[y] as f64 + 1e-9
                            || right < extents.right[y] as f64 + 1.0 - 1e-9
                        {
                            return Some((f, y, i));
                        }
                    }

                    covered_from = covered_from.min(top);
                    covered_to = covered_to.max(bottom);
                }

                if covered_from > y as f64 + 1e-9 || covered_to < y as f64 + 1.0 - 1e-9 {
                    return Some((f, y, usize::MAX));
                }
            }
        }

        None
    }

    #[test]
    fn the_strips_rebuilt_from_a_file_cover_every_solid_pixel() {
        let mut seed = 11;

        for _ in 0..3000 {
            // heights that don't divide evenly by the number of strips, and frames with empty rows
            let width = 1 + (random(&mut seed) % 300) as usize;
            let height = 1 + (random(&mut seed) % 70) as usize;
            let count = 1 + (random(&mut seed) % 12) as usize;

            let frames: Vec<RowExtents> = (0..1 + random(&mut seed) % 3)
                .map(|_| {
                    let mut extents = RowExtents {
                        left: vec![-1; height],
                        right: vec![-1; height],
                    };
                    for y in 0..height {
                        if random(&mut seed) % 4 == 0 {
                            continue;
                        }
                        let left = random(&mut seed) as usize % width;
                        extents.left[y] = left as i32;
                        extents.right[y] =
                            (left + random(&mut seed) as usize % (width - left)) as i32;
                    }
                    extents
                })
                .collect();

            for range in [Some((0, height)), solid_rows(&frames)]
                .into_iter()
                .flatten()
            {
                for bits in [4, 8, 16] {
                    let strips = Strips::new(&frames, width, 1, 1, count, bits, range).unwrap();
                    let read = Strips::from_bytes(&strips.to_bytes()).unwrap();

                    assert_eq!(
                        first_uncovered_pixel(&read, &frames, width),
                        None,
                        "{width}x{height}, {count} strips, rows {range:?}, {bits} bits"
                    );

                    // the second version has the same rectangles when it is given the same rows
                    let cuts = Strips::grid_cuts(count, range);
                    let second =
                        Strips::with_cuts(&frames, width, 1, 1, bits, &cuts, QuadShape::Rectangle)
                            .unwrap();

                    assert_eq!(second.edges, strips.edges);
                    assert_eq!(second.cuts, read.cuts);
                    assert_eq!(second.coverage(), strips.coverage());
                }
            }
        }
    }

    #[test]
    fn values_of_4_bits_go_two_to_a_byte() {
        // a frame of 16 pixels by 2 rows: pixels 3 to 11 on the first row, 0 to 15 on the second
        let frames = [RowExtents {
            left: vec![3, 0],
            right: vec![11, 15],
        }];
        let strips = Strips::new(&frames, 16, 1, 1, 2, 4, (0, 2)).unwrap();

        // fifteenths of the frame, outwards: 3/16 is 2.8 fifteenths, 12/16 is 11.25
        assert_eq!(strips.edges, [2, 12, 0, 15]);
        // left in the high half of the byte, right in the low half
        assert_eq!(strips.to_bytes()[STRIPS_HEADER..], [0x2c, 0x0f]);
        assert_eq!(strips.sides(0, 0)[..2], [2.0 / 15.0, 12.0 / 15.0]);

        // four values are two bytes: the top row of the strip, then its bottom row
        let leaning =
            Strips::with_cuts(&frames, 16, 1, 1, 4, &[0, 2], QuadShape::Trapezoid).unwrap();
        let bytes = leaning.to_bytes();

        assert_eq!(bytes.len(), STRIPS_HEADER_2 + 2 * 2 + 2);
        assert_eq!(Strips::from_bytes(&bytes).unwrap().edges, leaning.edges);

        // a file that is cut short, or that has a byte too many
        assert!(Strips::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        assert!(Strips::from_bytes(&[&bytes[..], &[0]].concat()).is_err());
    }

    #[test]
    fn the_strips_of_the_second_version_cover_every_solid_pixel() {
        let mut seed = 23;

        for round in 0..1500 {
            let width = 1 + (random(&mut seed) % 300) as usize;
            let height = 1 + (random(&mut seed) % 70) as usize;
            let count = 1 + (random(&mut seed) % 12) as usize;
            let frames: Vec<RowExtents> = (0..1 + random(&mut seed) % 4)
                .map(|_| random_extents(&mut seed, width, height))
                .collect();

            for shape in [QuadShape::Rectangle, QuadShape::Trapezoid] {
                // the rows that are picked for the frames together, or the ones of a grid
                let cuts = if round % 3 == 0 {
                    Strips::grid_cuts(count, solid_rows(&frames).unwrap_or((0, height)))
                } else {
                    get_shared_cuts(&frames, width, count, shape)
                };

                for bits in [4, 8, 16] {
                    let strips =
                        Strips::with_cuts(&frames, width, 1, 1, bits, &cuts, shape).unwrap();
                    let read = Strips::from_bytes(&strips.to_bytes()).unwrap();
                    let about = format!("{width}x{height}, rows {cuts:?}, {shape:?}, {bits} bits");

                    assert_eq!(read.edges, strips.edges, "{about}");
                    assert_eq!(read.strips as usize, cuts.len() - 1, "{about}");
                    assert_eq!(
                        first_uncovered_pixel(&read, &frames, width),
                        None,
                        "{about}"
                    );

                    // and never more than the quads they are made from, but for the rounding:
                    // less than a value on each side, of every strip that has pixels
                    let max = ((1u32 << bits) - 1) as f64;
                    let exact: f64 = frames
                        .iter()
                        .flat_map(|extents| get_quads_at(extents, width, &cuts, shape))
                        .map(|quad| quad.area())
                        .sum::<f64>()
                        / (width * height * frames.len()) as f64;

                    assert!(read.coverage() >= exact - 1e-9, "{about}");
                    assert!(read.coverage() <= exact + 2.0 / max + 1e-9, "{about}");
                }
            }
        }
    }

    /// Random spans for the rows of an image, some of them empty.
    fn random_extents(seed: &mut u32, width: usize, height: usize) -> RowExtents {
        let mut extents = RowExtents {
            left: vec![-1; height],
            right: vec![-1; height],
        };

        for y in 0..height {
            if random(seed) % 5 == 0 {
                continue;
            }
            let left = random(seed) as usize % width;
            extents.left[y] = left as i32;
            extents.right[y] = (left + random(seed) as usize % (width - left)) as i32;
        }

        extents
    }

    /// Tells if a convex polygon contains every point, its border included.
    fn contains(polygon: &[Point], points: &[Point]) -> bool {
        let mut side = 0.0;

        for i in 0..polygon.len() {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            let length = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt().max(1.0);

            for p in points {
                let distance = cross(b.x - a.x, b.y - a.y, p.x - a.x, p.y - a.y) / length;

                if distance.abs() < 1e-6 {
                    continue;
                }
                if side == 0.0 {
                    side = distance.signum();
                } else if distance.signum() != side {
                    return false;
                }
            }
        }

        true
    }

    #[test]
    fn the_hull_is_the_one_of_the_corners_of_every_solid_pixel() {
        let mut seed = 21;

        for _ in 0..500 {
            let width = 1 + random(&mut seed) as usize % 40;
            let height = 1 + random(&mut seed) as usize % 40;
            let extents = random_extents(&mut seed, width, height);

            // the slow way: the four corners of every pixel of every span
            let mut corners = Vec::new();
            for y in 0..height {
                if extents.left[y] == -1 {
                    continue;
                }
                for x in extents.left[y]..=extents.right[y] {
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        corners.push(Point {
                            x: (x + dx) as f64,
                            y: (y + dy) as f64,
                        });
                    }
                }
            }

            assert_eq!(make_hull(&extreme_points(&extents)), make_hull(&corners));
        }
    }

    #[test]
    fn the_hull_of_rows_is_the_one_of_their_points_vertex_for_vertex() {
        let mut seed = 41;

        for round in 0..3000 {
            // narrow and short sprites have their points on a few lines
            let width = 1 + random(&mut seed) as usize % if round % 3 == 0 { 3 } else { 60 };
            let height = 1 + random(&mut seed) as usize % if round % 5 == 0 { 3 } else { 60 };
            let extents = random_extents(&mut seed, width, height);

            assert_eq!(
                hull_of_rows(&extents),
                make_hull(&extreme_points(&extents)),
                "{:?} {:?}",
                extents.left,
                extents.right
            );
        }

        let empty = RowExtents {
            left: vec![-1; 4],
            right: vec![-1; 4],
        };

        assert_eq!(hull_of_rows(&empty), Vec::new());
    }

    #[test]
    fn a_polygon_has_three_vertices_at_least() {
        let mut seed = 42;

        for _ in 0..50 {
            let width = 2 + random(&mut seed) as usize % 30;
            let height = 2 + random(&mut seed) as usize % 30;
            let extents = random_extents(&mut seed, width, height);
            let bake = |vertices| {
                bake_extents(
                    &extents,
                    width,
                    settings(Algorithm::ConvexHull { vertices }),
                    (width as f64, height as f64),
                    (1, 1),
                    (0, 0),
                )
            };
            let triangle = bake(3);

            // fewer than a polygon can have is the fewest it can have
            for vertices in 0..3 {
                let geometry = bake(vertices);

                assert_eq!(geometry.positions, triangle.positions);
                assert_eq!(geometry.index, triangle.index);
            }

            assert!(triangle.positions.len() <= 3 * 3);
        }
    }

    #[test]
    fn a_simplified_polygon_contains_the_hull_and_stays_in_the_image() {
        let mut seed = 22;

        for _ in 0..3000 {
            let width = 2 + random(&mut seed) as usize % 100;
            let height = 2 + random(&mut seed) as usize % 60;
            let hull = make_hull(&extreme_points(&random_extents(&mut seed, width, height)));
            let vertices = 4 + random(&mut seed) as usize % 7;
            let bounds = Bounds {
                width: width as f64,
                height: height as f64,
            };

            let simplified = simplify_convex_hull_within(&hull, vertices, bounds);

            assert!(simplified.len() <= vertices);
            assert!(
                contains(&simplified, &hull),
                "{width}x{height} to {vertices}"
            );
            assert!(simplified.iter().all(|p| {
                p.x >= -1e-6
                    && p.y >= -1e-6
                    && p.x <= bounds.width + 1e-6
                    && p.y <= bounds.height + 1e-6
            }));

            // free to leave the image, it still contains the hull
            assert!(contains(
                &simplify_convex_hull(&hull, vertices, None).0,
                &hull
            ));
        }
    }

    #[test]
    fn a_triangle_contains_the_hull() {
        let mut seed = 23;

        for _ in 0..500 {
            let width = 2 + random(&mut seed) as usize % 100;
            let height = 2 + random(&mut seed) as usize % 60;
            let hull = make_hull(&extreme_points(&random_extents(&mut seed, width, height)));

            let equal_sides = enclosing_triangle(&hull);
            assert_eq!(equal_sides.len(), 3);
            assert!(contains(&equal_sides, &hull));

            // and the one that is looked for is around it too, with less in it
            let triangle = fit_triangle(&hull);
            assert_eq!(triangle.len(), 3);
            assert!(contains(&triangle, &hull), "{width}x{height}");
            assert!(calc_polygon_area(&triangle) <= calc_polygon_area(&equal_sides));
        }
    }

    #[test]
    fn the_triangle_is_the_smallest_there_is() {
        let corners = |points: &[(f64, f64)]| -> Vec<Point> {
            points.iter().map(|&(x, y)| Point { x, y }).collect()
        };

        // around a rectangle, it is twice as large: two of its sides are on sides of the
        // rectangle, and the opposite corner is in the middle of the third
        let rectangle = corners(&[(1.0, 2.0), (7.0, 2.0), (7.0, 5.0), (1.0, 5.0)]);
        let triangle = fit_triangle(&rectangle);

        assert!(contains(&triangle, &rectangle));
        assert!((calc_polygon_area(&triangle) - 36.0).abs() < 1e-9);

        // around a triangle, it is the triangle
        let hull = corners(&[(0.0, 0.0), (9.0, 1.0), (4.0, 6.0)]);
        assert!((calc_polygon_area(&fit_triangle(&hull)) - calc_polygon_area(&hull)).abs() < 1e-9);

        // and around anything, no triangle with its sides on sides of the hull is smaller. With
        // few sides, neither is one with two of them and a third that touches a vertex in its
        // middle, which is the only other way to be the smallest
        let mut seed = 27;
        let mut exact = 0;

        for round in 0..300 {
            let width = 2 + random(&mut seed) as usize % 30;
            let height = 2 + random(&mut seed) as usize % 30;
            let mut extents = random_extents(&mut seed, width, height);

            // every other one is round, for a hull with more sides
            if round % 2 == 1 {
                let (rx, ry) = (width as f64 / 2.0, height as f64 / 2.0);

                for y in 0..height {
                    let reach = rx * (1.0 - ((y as f64 + 0.5 - ry) / ry).powi(2)).sqrt();
                    extents.left[y] = (rx - reach) as i32;
                    extents.right[y] = ((rx + reach) as i32).min(width as i32 - 1);
                }
            }

            let hull = make_hull(&extreme_points(&extents));
            let n = hull.len();

            // a sprite without pixels
            if n == 0 {
                continue;
            }

            let flush = Flush::new(&hull, None);
            let mut on_sides = f64::INFINITY;
            let mut pivoted = f64::INFINITY;

            for i in 0..n {
                for j in (0..n).filter(|&j| j != i) {
                    for k in (0..n).filter(|&k| k != i && k != j) {
                        // the three in the order of the hull, each going on to the next
                        if (j + n - i) % n + (k + n - j) % n + (i + n - k) % n != n {
                            continue;
                        }
                        if let (Some(a), Some(b), Some(c)) =
                            (flush.cost(i, j), flush.cost(j, k), flush.cost(k, i))
                        {
                            on_sides = on_sides.min(flush.area() + a.1 + b.1 + c.1);
                        }
                    }

                    if let Some((_, area)) = flush.pivoted(i, j, f64::INFINITY) {
                        pivoted = pivoted.min(area);
                    }
                }
            }

            let triangle = fit_triangle(&hull);
            let area = calc_polygon_area(&triangle);
            let smallest = if n <= MAX_TRIANGLE_SIDES {
                exact += 1;
                on_sides.min(pivoted)
            } else {
                on_sides
            };

            assert!(contains(&triangle, &hull));
            assert!(
                area <= smallest * (1.0 + 1e-9),
                "{area} for a hull of {n} sides that fits in {smallest}"
            );
            assert!(area >= on_sides.min(pivoted) * (1.0 - 1e-9));
        }

        assert!(exact > 50 && exact < 250);
    }

    #[test]
    fn the_polygon_is_the_smallest_with_its_sides_on_sides_of_the_hull() {
        let mut seed = 28;
        let mut smaller = 0;

        for _ in 0..400 {
            let width = 2 + random(&mut seed) as usize % 12;
            let height = 2 + random(&mut seed) as usize % 12;
            let hull = make_hull(&extreme_points(&random_extents(&mut seed, width, height)));
            let n = hull.len();

            if n > 13 {
                continue;
            }

            let inside = Bounds {
                width: width as f64,
                height: height as f64,
            };

            for bounds in [None, Some(inside)] {
                let flush = Flush::new(&hull, bounds);

                for desired in 4..=7 {
                    // every choice of sides of the hull for the polygon to have its sides on
                    let mut smallest = f64::INFINITY;

                    for chosen in 1u32..1 << n {
                        let sides: Vec<usize> = (0..n).filter(|i| chosen >> i & 1 == 1).collect();
                        let links: Option<Vec<(usize, f64)>> = (0..sides.len())
                            .map(|k| flush.cost(sides[k], sides[(k + 1) % sides.len()]))
                            .collect();
                        let Some(links) = links else { continue };

                        if links.iter().map(|link| link.0).sum::<usize>() <= desired {
                            let area = flush.area() + links.iter().map(|link| link.1).sum::<f64>();
                            smallest = smallest.min(area);
                        }
                    }

                    let polygon = fit_polygon(&hull, desired, bounds);
                    let area = calc_polygon_area(&polygon);
                    let collapsed = match bounds {
                        Some(bounds) => simplify_convex_hull(&hull, desired, Some(bounds)).0,
                        None => simplify_convex_hull(&hull, desired, None).0,
                    };

                    assert!(polygon.len() <= desired);
                    assert!(contains(&polygon, &hull));
                    assert!(
                        (area - smallest).abs() <= 1e-9 * smallest,
                        "{area} for {desired} vertices around {n} sides, the smallest is {smallest}"
                    );

                    // which collapsing edges one at a time doesn't always find
                    assert!(area <= calc_polygon_area(&collapsed) * (1.0 + 1e-12));
                    if area < calc_polygon_area(&collapsed) * (1.0 - 1e-9) {
                        smaller += 1;
                    }
                }
            }
        }

        assert!(smaller > 100);
    }

    #[test]
    fn the_best_sides_to_keep_are_not_always_the_last_ones_left() {
        let (data, width, height) = image(&[
            ".######.", ".######.", "######..", "######..", "#####...", "####....", "###.....",
            "###.....",
        ]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let hull = make_hull(&extreme_points(&scan_row_extents_alpha(&pixels, 128)));
        let bounds = Bounds {
            width: 8.0,
            height: 8.0,
        };

        // collapsing the cheapest edge every time ends on 56 of the 64 pixels of the image
        let collapsed = collapse_edges(&hull, 4, Some(bounds), 0);
        let collapsed = or_in_bounding_box(collapsed, &hull, 4);
        assert_eq!(calc_polygon_area(&collapsed), 56.0);

        // where the top, the left, the bottom and the slope on the right only take 48
        let geometry = bake(
            &pixels,
            settings(Algorithm::ConvexHull { vertices: 4 }),
            (1, 1),
            (0, 0),
        );

        assert_eq!(geometry.area_reduction, 1.0 - 48.0 / 64.0);
        #[rustfmt::skip]
        assert_eq!(geometry.positions, [
            0.5, 0.5, 0.0,   -0.5, 0.5, 0.0,   -0.5, -0.5, 0.0,   0.0, -0.5, 0.0,
        ]);
    }

    #[test]
    fn a_hull_with_many_sides_is_fitted_from_the_sides_that_are_kept() {
        // a circle of a size that no frame of a flipbook has, with a few hundred sides
        let extents = RowExtents {
            left: (0..2000)
                .map(|y| 1000 - ((1000.0f64.powi(2) - (y as f64 - 999.5).powi(2)).sqrt() as i32))
                .collect(),
            right: (0..2000)
                .map(|y| 999 + ((1000.0f64.powi(2) - (y as f64 - 999.5).powi(2)).sqrt() as i32))
                .collect(),
        };
        let hull = make_hull(&extreme_points(&extents));
        let bounds = Bounds {
            width: 2000.0,
            height: 2000.0,
        };

        assert!(hull.len() > 4 * MAX_SIDES);

        for desired in [4, 6, 8, 12] {
            let polygon = fit_polygon(&hull, desired, Some(bounds));
            let collapsed = simplify_convex_hull(&hull, desired, Some(bounds)).0;

            assert!(polygon.len() <= desired);
            assert!(contains(&polygon, &hull));
            assert!(calc_polygon_area(&polygon) <= calc_polygon_area(&collapsed) * (1.0 + 1e-12));
        }

        let triangle = fit_triangle(&hull);
        assert!(contains(&triangle, &hull));
        // an equilateral triangle is the smallest around a circle: 3√3 r²
        assert!(calc_polygon_area(&triangle) < 3.0 * 3f64.sqrt() * 1000.0 * 1000.0 * 1.01);
    }

    #[test]
    fn the_polygon_faces_the_camera_like_the_quads() {
        let (data, width, height) = image(&[
            "...##...", "..####..", ".######.", "########", "########", ".######.", "..####..",
            "...##...",
        ]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };

        for algorithm in [
            Algorithm::ConvexHull { vertices: 3 },
            Algorithm::ConvexHull { vertices: 4 },
            Algorithm::ConvexHull { vertices: 8 },
            Algorithm::StackedQuads {
                quads: 3,
                split: Split::Optimal,
            },
        ] {
            let geometry = bake(&pixels, settings(algorithm), (1, 1), (0, 0));
            let at = |i: u32| {
                let i = i as usize * 3;
                (
                    geometry.positions[i] as f64,
                    geometry.positions[i + 1] as f64,
                )
            };

            assert!(!geometry.index.is_empty());

            // counter clockwise with y up
            for triangle in geometry.index.chunks_exact(3) {
                let (a, b, c) = (at(triangle[0]), at(triangle[1]), at(triangle[2]));
                assert!(cross(b.0 - a.0, b.1 - a.1, c.0 - a.0, c.1 - a.1) > 0.0);
            }
        }
    }

    #[test]
    fn the_optimal_cuts_have_the_smallest_area() {
        // the smallest area that can be reached by cutting the rows in at most `count` groups
        fn brute_force(extents: &RowExtents, from: usize, remaining: usize) -> f64 {
            let rows = extents.left.len();
            if from == rows {
                return 0.0;
            }
            if remaining == 0 {
                return f64::INFINITY;
            }

            let mut best = f64::INFINITY;
            for to in from + 1..=rows {
                let area = match get_band(extents, from as i32, to as i32) {
                    Some(band) => ((band.bottom - band.top) * (band.right - band.left)) as f64,
                    None => 0.0,
                };
                best = best.min(area + brute_force(extents, to, remaining - 1));
            }
            best
        }

        let mut seed = 24;

        for _ in 0..300 {
            let width = 1 + random(&mut seed) as usize % 12;
            let height = 1 + random(&mut seed) as usize % 11;
            let extents = random_extents(&mut seed, width, height);
            let count = 1 + random(&mut seed) as usize % 5;

            let bands = get_stacked_bands(&extents, count, Split::Optimal);
            let area: i32 = bands
                .iter()
                .map(|b| (b.bottom - b.top) * (b.right - b.left))
                .sum();

            assert!(bands.len() <= count);
            assert_eq!(area as f64, brute_force(&extents, 0, count));

            // and whatever the split, every solid pixel is under a quad
            for split in [Split::Optimal, Split::Uniform, Split::Grid { rows: None }] {
                let bands = get_stacked_bands(&extents, count, split);

                for y in 0..height {
                    if extents.left[y] == -1 {
                        continue;
                    }
                    let row = y as i32;
                    let band = bands
                        .iter()
                        .find(|b| b.top <= row && row < b.bottom)
                        .unwrap();
                    assert!(band.left <= extents.left[y] && band.right > extents.right[y]);
                }
            }
        }
    }

    #[test]
    fn padding_the_spans_is_padding_the_pixels() {
        let mut seed = 25;

        for _ in 0..300 {
            let width = 1 + random(&mut seed) as usize % 30;
            let height = 1 + random(&mut seed) as usize % 30;
            let padding = random(&mut seed) as usize % 4;

            // an image with holes, so that spans are not the whole story
            let mut data = vec![0u8; width * height * 4];
            for i in 0..width * height {
                if random(&mut seed) % 6 == 0 {
                    data[i * 4 + 3] = 255;
                }
            }

            // every solid pixel becomes a square of solid pixels
            let mut grown = vec![0u8; data.len()];
            for y in 0..height {
                for x in 0..width {
                    if data[(y * width + x) * 4 + 3] == 0 {
                        continue;
                    }
                    for gy in y.saturating_sub(padding)..=(y + padding).min(height - 1) {
                        for gx in x.saturating_sub(padding)..=(x + padding).min(width - 1) {
                            grown[(gy * width + gx) * 4 + 3] = 255;
                        }
                    }
                }
            }

            let scan = |data: &[u8]| {
                let pixels = Pixels {
                    data,
                    stride: width,
                    x: 0,
                    y: 0,
                    width,
                    height,
                };
                scan_row_extents_alpha(&pixels, 128)
            };
            let padded = pad_extents(&scan(&data), width, padding);
            let expected = scan(&grown);

            assert_eq!((padded.left, padded.right), (expected.left, expected.right));
        }
    }

    #[test]
    fn filters_tell_which_pixels_are_solid() {
        // red, half transparent green, dim blue, white
        let data = [
            255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 60, 255, 255, 255, 255, 255,
        ];
        let pixels = Pixels {
            data: &data,
            stride: 4,
            x: 0,
            y: 0,
            width: 4,
            height: 1,
        };
        let span = |settings: Settings| {
            let extents = scan_row_extents(&pixels, &settings);
            (extents.left[0], extents.right[0])
        };
        let with = |filter, threshold| Settings {
            filter,
            threshold,
            ..Settings::default()
        };

        // everything but the half transparent green
        assert_eq!(span(with(Filter::Alpha, 0.6)), (0, 3));
        assert_eq!(
            scan_row_extents(&pixels, &with(Filter::Alpha, 0.6)).left,
            [0]
        );
        // green is the brightest of the colors, and blue here is dim
        assert_eq!(span(with(Filter::Luminance, 0.5)), (1, 3));
        assert_eq!(span(with(Filter::Luminance, 0.1)), (0, 3));
        assert_eq!(span(with(Filter::Luminance, 0.8)), (3, 3));
        // a pure color is a third of the way to white
        assert_eq!(span(with(Filter::Value, 0.3)), (0, 3));
        assert_eq!(span(with(Filter::Value, 0.4)), (3, 3));
        // without white, then without what is close to red
        let no_white = Settings {
            transparent_color: Some([255, 255, 255]),
            ..with(Filter::Alpha, 0.1)
        };
        assert_eq!(span(no_white), (0, 2));
        let no_red = Settings {
            transparent_color: Some([250, 5, 0]),
            ..with(Filter::Alpha, 0.1)
        };
        assert_eq!(span(no_red), (1, 3));

        // the alpha filter is the same pixel by pixel as it is many pixels at a time
        let mut seed = 26;
        for _ in 0..200 {
            let width = 1 + random(&mut seed) as usize % 50;
            let height = 1 + random(&mut seed) as usize % 8;
            let data: Vec<u8> = (0..width * height * 4)
                .map(|_| random(&mut seed) as u8)
                .collect();
            let threshold = [0.0, 0.01, 0.5, 0.99, 1.0][random(&mut seed) as usize % 5];
            let settings = with(Filter::Alpha, threshold);

            let fast = scan_row_extents(
                &Pixels {
                    data: &data,
                    stride: width,
                    x: 0,
                    y: 0,
                    width,
                    height,
                },
                &settings,
            );
            let slow: Vec<i32> = (0..height)
                .map(|y| {
                    let solid = |x: &usize| is_solid(&settings, &data[(y * width + x) * 4..][..4]);
                    (0..width).find(solid).map_or(-1, |x| x as i32)
                })
                .collect();

            assert_eq!(fast.left, slow);
        }
    }

    #[test]
    fn padding_leaves_pixels_around_the_sprite() {
        let (data, width, height) = image(&[
            "........", "........", "...##...", "........", "........", "#.......",
        ]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let extents = scan_row_extents_alpha(&pixels, 128);

        // a row above and below the two pixels, a pixel on each side, and not past the left border
        let padded = pad_extents(&extents, width, 1);
        assert_eq!(padded.left, [-1, 2, 2, 2, 0, 0]);
        assert_eq!(padded.right, [-1, 5, 5, 5, 1, 1]);

        let same = pad_extents(&extents, width, 0);
        assert_eq!(
            (same.left, same.right),
            (extents.left.clone(), extents.right.clone())
        );

        // and the geometry is made around it: 2 pixels of 8, then 2 more on each side
        let (data, width, height) = image(&[
            "........", "........", "........", "...##...", "...##...", "........", "........",
            "........",
        ]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let quad = Algorithm::StackedQuads {
            quads: 1,
            split: Split::Optimal,
        };
        let padded = bake(
            &pixels,
            Settings {
                padding: 2,
                ..settings(quad)
            },
            (1, 1),
            (0, 0),
        );

        assert_eq!(
            bake(&pixels, settings(quad), (1, 1), (0, 0)).positions[..2],
            [-0.125, 0.125]
        );
        assert_eq!(padded.positions[..2], [-0.375, 0.375]);
    }

    #[test]
    fn merged_extents_cover_both_sprites() {
        let (data, width, height) = image(&["##......", "......##", "........", "...#...."]);
        let frame = |x| {
            scan_row_extents_alpha(
                &Pixels {
                    data: &data,
                    stride: width,
                    x,
                    y: 0,
                    width: 4,
                    height,
                },
                128,
            )
        };

        let mut merged = frame(0);
        merge_extents(&mut merged, &frame(4));

        assert_eq!(merged.left, [0, 2, -1, 3]);
        assert_eq!(merged.right, [1, 3, -1, 3]);
    }

    #[test]
    fn the_block_scan_finds_the_same_spans_as_the_simple_one() {
        let mut seed = 7;

        for _ in 0..2000 {
            let width = 1 + (random(&mut seed) % 90) as usize;
            let height = 1 + (random(&mut seed) % 12) as usize;
            // from mostly empty to mostly solid
            let density = [2, 40, 200, 254][(random(&mut seed) % 4) as usize];
            let data: Vec<u8> = (0..width * height * 4)
                .map(|_| {
                    if random(&mut seed) % 255 < density {
                        (random(&mut seed) % 256) as u8
                    } else {
                        0
                    }
                })
                .collect();

            // a slice in the middle of the image, as for a frame of an atlas
            let x = (random(&mut seed) as usize) % width;
            let y = (random(&mut seed) as usize) % height;
            let pixels = Pixels {
                data: &data,
                stride: width,
                x,
                y,
                width: 1 + (random(&mut seed) as usize) % (width - x),
                height: 1 + (random(&mut seed) as usize) % (height - y),
            };

            for min_alpha in [0, 1, 128, 255, 256] {
                let fast = scan_row_extents_alpha(&pixels, min_alpha);
                let simple = scan_row_extents_alpha_simple(&pixels, min_alpha);

                assert_eq!(fast.left, simple.left);
                assert_eq!(fast.right, simple.right);
            }
        }
    }

    /// The area of quads, and the first solid pixel that none of them covers.
    fn uncovered(quads: &[Trapezoid], extents: &RowExtents) -> Option<usize> {
        (0..extents.left.len()).find(|&y| {
            let (l, r) = (extents.left[y], extents.right[y]);

            l != -1
                && !quads.iter().any(|quad| {
                    let at = |ends: (f64, f64), row: usize| {
                        let height = (quad.bottom - quad.top) as f64;
                        ends.0 + (ends.1 - ends.0) * (row as f64 - quad.top as f64) / height
                    };

                    quad.top <= y as i32
                        && quad.bottom > y as i32
                        && [y, y + 1].iter().all(|&row| {
                            at(quad.left, row) <= l as f64 + 1e-9
                                && at(quad.right, row) >= r as f64 + 1.0 - 1e-9
                        })
                })
        })
    }

    #[test]
    fn quads_that_lean_follow_the_sides_of_the_sprite() {
        // stairs that go down to the right: a quad that leans follows them, a rectangle is as
        // wide as the last step all the way up
        let (data, width, height) = image(&[
            "#.......", "#.......", "##......", "##......", "###.....", "###.....", "####....",
            "####....",
        ]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let one_quad = |quad_shape| {
            bake(
                &pixels,
                Settings {
                    quad_shape,
                    ..settings(Algorithm::StackedQuads {
                        quads: 1,
                        split: Split::Optimal,
                    })
                },
                (1, 1),
                (0, 0),
            )
        };

        let rectangle = one_quad(QuadShape::Rectangle);
        let leaning = one_quad(QuadShape::Trapezoid);

        assert_eq!(rectangle.area_reduction, 1.0 - 32.0 / 64.0);

        // its right side goes through the corner of every step: a pixel wide at the top, five
        // at the bottom, for the 20 pixels of the sprite
        assert_eq!(leaning.index, [0, 2, 3, 0, 3, 1]);
        #[rustfmt::skip]
        assert_eq!(leaning.positions, [
            -0.5, 0.5, 0.0,   -0.375, 0.5, 0.0,   -0.5, -0.5, 0.0,   0.125, -0.5, 0.0,
        ]);
        assert_eq!(leaning.area_reduction, 1.0 - 24.0 / 64.0);

        // a side never leaves the image: where the sprite is as wide as it at the bottom, the
        // side that would have to is vertical
        let (data, width, height) = image(&["#...", "##..", "###.", "####"]);
        let pixels = Pixels {
            data: &data,
            stride: width,
            x: 0,
            y: 0,
            width,
            height,
        };
        let geometry = bake(
            &pixels,
            Settings {
                quad_shape: QuadShape::Trapezoid,
                ..settings(Algorithm::StackedQuads {
                    quads: 1,
                    split: Split::Optimal,
                })
            },
            (1, 1),
            (0, 0),
        );

        assert!(geometry.positions.iter().all(|v| v.abs() <= 0.5));
        assert_eq!(geometry.area_reduction, 0.0);
    }

    #[test]
    fn the_optimal_cuts_of_quads_that_lean_have_the_smallest_area() {
        fn brute_force(extents: &RowExtents, width: usize, from: usize, remaining: usize) -> f64 {
            let rows = extents.left.len();
            if from == rows {
                return 0.0;
            }
            if remaining == 0 {
                return f64::INFINITY;
            }

            (from + 1..=rows)
                .map(|to| {
                    get_trapezoid(extents, width, from as i32, to as i32, true)
                        .map_or(0.0, |quad| quad.area())
                        + brute_force(extents, width, to, remaining - 1)
                })
                .fold(f64::INFINITY, f64::min)
        }

        let mut seed = 29;

        for _ in 0..300 {
            let width = 1 + random(&mut seed) as usize % 12;
            let height = 1 + random(&mut seed) as usize % 11;
            let extents = random_extents(&mut seed, width, height);
            let count = 1 + random(&mut seed) as usize % 5;

            let quads = get_stacked_trapezoids(&extents, width, count, Split::Optimal);
            let area: f64 = quads.iter().map(Trapezoid::area).sum();
            let smallest = brute_force(&extents, width, 0, count);

            assert!(quads.len() <= count);
            assert!((area - smallest).abs() < 1e-9, "{area} and {smallest}");

            // never more than the rectangles on the same rows, whatever the split
            for split in [Split::Optimal, Split::Uniform, Split::Grid { rows: None }] {
                let quads = get_stacked_trapezoids(&extents, width, count, split);
                let rectangles: i32 = get_stacked_bands(&extents, count, split)
                    .iter()
                    .map(|b| (b.bottom - b.top) * (b.right - b.left))
                    .sum();

                assert_eq!(uncovered(&quads, &extents), None);
                assert!(quads.iter().map(Trapezoid::area).sum::<f64>() <= rectangles as f64 + 1e-9);
                assert!(quads.iter().all(|quad| {
                    [quad.left.0, quad.left.1, quad.right.0, quad.right.1]
                        .iter()
                        .all(|&x| (0.0..=width as f64).contains(&x))
                        && quad.left.0 <= quad.right.0
                        && quad.left.1 <= quad.right.1
                }));
            }
        }
    }

    #[test]
    fn shared_cuts_are_the_best_rows_to_cut_every_sprite_on() {
        // two frames: where the first one gets wider is where the second one gets narrower
        let (data, width, height) = image(&[
            "#...####", "#...####", "#...####", "#...####", "#...####", "####...#", "####...#",
            "####...#",
        ]);
        let frames: Vec<RowExtents> = [0, 4]
            .map(|x| {
                scan_row_extents_alpha(
                    &Pixels {
                        data: &data,
                        stride: width,
                        x,
                        y: 0,
                        width: 4,
                        height,
                    },
                    128,
                )
            })
            .into();

        // equal heights cut through both, the shared cut is where they change
        let cuts = get_shared_cuts(&frames, 4, 2, QuadShape::Rectangle);
        assert_eq!(cuts, [0, 5, 8]);

        let area = |cuts: &[i32], shape| -> f64 {
            frames
                .iter()
                .flat_map(|extents| get_quads_at(extents, 4, cuts, shape))
                .map(|quad| quad.area())
                .sum()
        };
        assert_eq!(area(&cuts, QuadShape::Rectangle), 5.0 + 12.0 + 20.0 + 3.0);
        assert_eq!(
            area(&[0, 4, 8], QuadShape::Rectangle),
            4.0 + 16.0 + 16.0 + 16.0
        );

        // the same quads as the grid when the rows are the ones of the grid
        assert_eq!(
            get_quads_at(&frames[0], 4, &[0, 4, 8], QuadShape::Rectangle),
            get_stacked_bands(&frames[0], 2, Split::Grid { rows: None })
                .iter()
                .map(Trapezoid::from)
                .collect::<Vec<_>>()
        );

        // no other rows are better, for either shape
        let mut seed = 30;

        for _ in 0..150 {
            let width = 1 + random(&mut seed) as usize % 12;
            let height = 1 + random(&mut seed) as usize % 9;
            let count = 1 + random(&mut seed) as usize % 4;
            let frames: Vec<RowExtents> = (0..1 + random(&mut seed) % 3)
                .map(|_| random_extents(&mut seed, width, height))
                .collect();
            let Some((first, last)) = solid_rows(&frames) else {
                continue;
            };

            for shape in [QuadShape::Rectangle, QuadShape::Trapezoid] {
                let total = |cuts: &[i32]| -> f64 {
                    frames
                        .iter()
                        .flat_map(|extents| get_quads_at(extents, width, cuts, shape))
                        .map(|quad| quad.area())
                        .sum()
                };

                // every way to pick the rows in between
                let inner = last - first - 1;
                let mut smallest = f64::INFINITY;

                for chosen in 0u32..1 << inner {
                    if chosen.count_ones() as usize > count - 1 {
                        continue;
                    }

                    let mut cuts = vec![first as i32];
                    cuts.extend(
                        (0..inner)
                            .filter(|i| chosen >> i & 1 == 1)
                            .map(|i| (first + 1 + i) as i32),
                    );
                    cuts.push(last as i32);
                    smallest = smallest.min(total(&cuts));
                }

                let cuts = get_shared_cuts(&frames, width, count, shape);

                assert_eq!(cuts.len(), count + 1);
                assert_eq!((cuts[0], cuts[count]), (first as i32, last as i32));
                assert!(
                    (total(&cuts) - smallest).abs() < 1e-9,
                    "{} for {cuts:?}, {smallest} at best",
                    total(&cuts)
                );

                for extents in &frames {
                    assert_eq!(
                        uncovered(&get_quads_at(extents, width, &cuts, shape), extents),
                        None
                    );
                }
            }
        }
    }

    #[test]
    fn cuts_are_moved_to_the_best_row_of_sprites_with_too_many_rows_to_try_them_all() {
        let mut seed = 31;

        for _ in 0..20 {
            let width = 2 + random(&mut seed) as usize % 60;
            let height = 300 + random(&mut seed) as usize % 600;
            let count = 2 + random(&mut seed) as usize % 8;

            // a shape that changes slowly, and whose changes don't fall on the rows that are tried
            let mut extents = RowExtents {
                left: vec![-1; height],
                right: vec![-1; height],
            };
            let mut span = (width as i32 / 2, width as i32 / 2);

            for y in 0..height {
                if random(&mut seed) % 37 == 0 {
                    span.0 = (random(&mut seed) as usize % width) as i32;
                    span.1 =
                        span.0 + (random(&mut seed) as usize % (width - span.0 as usize)) as i32;
                }
                extents.left[y] = span.0;
                extents.right[y] = span.1;
            }

            let area = |cuts: &[i32]| -> i32 {
                cuts.windows(2)
                    .filter_map(|rows| get_band(&extents, rows[0], rows[1]))
                    .map(|b| (b.bottom - b.top) * (b.right - b.left))
                    .sum()
            };

            // the cuts among the rows that are tried, then the ones that are returned
            let rows = height as i32;
            let candidates: Vec<i32> = (0..=MAX_CUTS)
                .map(|i| ((i as f64 * rows as f64) / MAX_CUTS as f64).round() as i32)
                .collect();
            let tried = get_optimal_cuts(&extents, &candidates, count, None);
            let bands = get_stacked_bands(&extents, count, Split::Optimal);
            let refined: i32 = bands
                .iter()
                .map(|b| (b.bottom - b.top) * (b.right - b.left))
                .sum();

            assert!(bands.len() <= count);
            assert!(refined <= area(&tried), "{refined} after {}", area(&tried));
        }
    }
}
