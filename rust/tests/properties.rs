//! What has to hold for every geometry, whatever the sprite and the options: every solid pixel is
//! under it entirely, and it stays in its frame when it is asked to. Checked the slow way, one
//! pixel at a time, on random sprites.

use diet_sprite_bake::{
    bake_extents, bake_quads, get_quads_at, get_shared_cuts, merge_extents, pad_extents,
    scan_row_extents, solid_rows, Algorithm, Geometry, Pixels, QuadShape, RowExtents, Settings,
    Split,
};

/// A small deterministic random number generator.
fn random(seed: &mut u32) -> u32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed
}

fn below(seed: &mut u32, limit: usize) -> usize {
    random(seed) as usize % limit.max(1)
}

/// Which pixels of a sprite are solid.
#[derive(Clone)]
struct Sprite {
    width: usize,
    height: usize,
    solid: Vec<bool>,
}

impl Sprite {
    fn at(&self, x: usize, y: usize) -> bool {
        self.solid[y * self.width + x]
    }

    /// A sprite of one of a few kinds: blobs, noise, lines, a full or an empty image.
    fn random(seed: &mut u32, width: usize, height: usize) -> Sprite {
        let mut solid = vec![false; width * height];

        match below(seed, 8) {
            // a few ellipses, which may be cut by the border
            0..=2 => {
                for _ in 0..1 + below(seed, 3) {
                    let (cx, cy) = (below(seed, width) as f64, below(seed, height) as f64);
                    let rx = 0.5 + below(seed, width) as f64 * 0.5;
                    let ry = 0.5 + below(seed, height) as f64 * 0.5;

                    for y in 0..height {
                        for x in 0..width {
                            let (dx, dy) = ((x as f64 - cx) / rx, (y as f64 - cy) / ry);
                            if dx * dx + dy * dy <= 1.0 {
                                solid[y * width + x] = true;
                            }
                        }
                    }
                }
            }
            // a few pixels anywhere
            3 => {
                for _ in 0..1 + below(seed, 6) {
                    solid[below(seed, width * height)] = true;
                }
            }
            // a thick line from a point to another, the diagonal shapes that rectangles fit badly
            4 | 5 => {
                let (x0, y0) = (below(seed, width) as f64, below(seed, height) as f64);
                let (x1, y1) = (below(seed, width) as f64, below(seed, height) as f64);
                let thickness = below(seed, 4) as f64;

                for step in 0..=200 {
                    let t = step as f64 / 200.0;
                    let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);

                    for py in 0..height {
                        for px in 0..width {
                            if (px as f64 - x).abs() <= thickness / 2.0
                                && (py as f64 - y).abs() <= thickness / 2.0
                            {
                                solid[py * width + px] = true;
                            }
                        }
                    }
                }
            }
            // every pixel
            6 => solid.fill(true),
            // none, or a single one in a corner
            _ => {
                if below(seed, 2) == 0 {
                    let x = [0, width - 1][below(seed, 2)];
                    let y = [0, height - 1][below(seed, 2)];
                    solid[y * width + x] = true;
                }
            }
        }

        Sprite {
            width,
            height,
            solid,
        }
    }

    /// The sprite as the frame at (x, y) of a larger image full of other things.
    fn extents(&self, seed: &mut u32) -> RowExtents {
        let (left, top) = (below(seed, 3), below(seed, 3));
        let stride = left + self.width + below(seed, 3);
        let rows = top + self.height + below(seed, 3);
        let mut data = vec![255u8; stride * rows * 4];

        for y in 0..self.height {
            for x in 0..self.width {
                if !self.at(x, y) {
                    data[((top + y) * stride + left + x) * 4 + 3] = 0;
                }
            }
        }

        let pixels = Pixels {
            data: &data,
            stride,
            x: left,
            y: top,
            width: self.width,
            height: self.height,
        };

        scan_row_extents(
            &pixels,
            &Settings {
                threshold: 0.5,
                ..Settings::default()
            },
        )
    }

    /// Every solid pixel becomes a square of solid pixels, and the pixels of another sprite are
    /// added: what a geometry with padding that covers two frames has to cover.
    fn grown(&self, other: Option<&Sprite>, padding: usize) -> Sprite {
        let mut solid = vec![false; self.solid.len()];

        for y in 0..self.height {
            for x in 0..self.width {
                if !(self.at(x, y) || other.is_some_and(|other| other.at(x, y))) {
                    continue;
                }
                for gy in y.saturating_sub(padding)..=(y + padding).min(self.height - 1) {
                    for gx in x.saturating_sub(padding)..=(x + padding).min(self.width - 1) {
                        solid[gy * self.width + gx] = true;
                    }
                }
            }
        }

        Sprite { solid, ..*self }
    }
}

type Polygon = Vec<(f64, f64)>;

/// The convex shapes a geometry is made of, in pixels: the polygon itself, or each of its quads.
/// Also checks that its triangles are these shapes, no more and no less.
fn shapes(geometry: &Geometry, algorithm: Algorithm, sprite: &Sprite) -> Vec<Polygon> {
    let points: Polygon = geometry
        .positions
        .chunks_exact(3)
        .map(|p| {
            (
                (p[0] as f64 + 0.5) * sprite.width as f64,
                (0.5 - p[1] as f64) * sprite.height as f64,
            )
        })
        .collect();

    assert_eq!(geometry.uv.len() / 2, points.len());
    assert!(geometry.index.iter().all(|&i| (i as usize) < points.len()));

    let shapes: Vec<Polygon> = match algorithm {
        Algorithm::ConvexHull { .. } => {
            if points.is_empty() {
                Vec::new()
            } else {
                vec![points.clone()]
            }
        }
        // top left, top right, bottom left, bottom right
        Algorithm::StackedQuads { .. } => points
            .chunks_exact(4)
            .map(|q| vec![q[0], q[1], q[3], q[2]])
            .collect(),
    };

    let area = |polygon: &Polygon| -> f64 {
        (0..polygon.len())
            .map(|i| {
                let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
                (a.0 * b.1 - b.0 * a.1) / 2.0
            })
            .sum::<f64>()
            .abs()
    };
    let of_shapes: f64 = shapes.iter().map(area).sum();
    let of_triangles: f64 = geometry
        .index
        .chunks_exact(3)
        .map(|t| area(&t.iter().map(|&i| points[i as usize]).collect()))
        .sum();
    let frame = (sprite.width * sprite.height) as f64;

    assert!(
        (of_shapes - of_triangles).abs() <= 1e-4 * frame,
        "the triangles cover {of_triangles} pixels, the shapes {of_shapes}"
    );
    assert!(
        (1.0 - geometry.area_reduction - of_shapes / frame).abs() <= 1e-4,
        "the area reduction is {} for {of_shapes} of {frame} pixels",
        geometry.area_reduction
    );

    shapes
}

/// Tells if a point is in a convex polygon, give or take what 32 bit positions lose.
fn inside(polygon: &Polygon, point: (f64, f64)) -> bool {
    let mut side = 0.0;

    for i in 0..polygon.len() {
        let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = (dx * dx + dy * dy).sqrt();

        if length < 1e-9 {
            continue;
        }

        let distance = (dx * (point.1 - a.1) - dy * (point.0 - a.0)) / length;

        if distance.abs() < 1e-4 {
            continue;
        }
        if side == 0.0 {
            side = distance.signum();
        } else if distance.signum() != side {
            return false;
        }
    }

    true
}

/// The first solid pixel whose square is not entirely in one of the shapes.
fn first_uncovered_pixel(shapes: &[Polygon], sprite: &Sprite) -> Option<(usize, usize)> {
    for y in 0..sprite.height {
        for x in 0..sprite.width {
            if !sprite.at(x, y) {
                continue;
            }

            let (x0, y0) = (x as f64, y as f64);
            let corners = [
                (x0, y0),
                (x0 + 1.0, y0),
                (x0, y0 + 1.0),
                (x0 + 1.0, y0 + 1.0),
            ];

            // a square is in a convex shape when its corners are
            if !shapes
                .iter()
                .any(|shape| corners.iter().all(|&corner| inside(shape, corner)))
            {
                return Some((x, y));
            }
        }
    }

    None
}

fn picture(sprite: &Sprite) -> String {
    (0..sprite.height)
        .map(|y| {
            (0..sprite.width)
                .map(|x| if sprite.at(x, y) { '#' } else { '.' })
                .collect::<String>()
                + "\n"
        })
        .collect()
}

/// Every algorithm and option that changes the shape of the geometry.
fn algorithms(rows: Option<(usize, usize)>) -> Vec<(String, Algorithm, bool, QuadShape)> {
    let mut all = Vec::new();

    // fewer than 3 vertices are 3
    for vertices in 1..=12 {
        for stay_inside in [true, false] {
            all.push((
                format!("{vertices} vertices, stay inside {stay_inside}"),
                Algorithm::ConvexHull { vertices },
                stay_inside,
                QuadShape::Rectangle,
            ));
        }
    }

    for quads in [1, 2, 3, 4, 5, 8, 13] {
        for (name, split) in [
            ("optimal", Split::Optimal),
            ("uniform", Split::Uniform),
            ("grid", Split::Grid { rows: None }),
            ("grid over the solid rows", Split::Grid { rows }),
        ] {
            for shape in [QuadShape::Rectangle, QuadShape::Trapezoid] {
                all.push((
                    format!("{quads} quads, {name}, {shape:?}"),
                    Algorithm::StackedQuads { quads, split },
                    true,
                    shape,
                ));
            }
        }
    }

    all
}

/// Fails when a geometry doesn't cover the solid pixels of a sprite, has more vertices than it
/// was asked for, or leaves the frame when it has to stay in it.
fn check(
    geometry: &Geometry,
    algorithm: Algorithm,
    stay_inside: bool,
    covered: &Sprite,
    name: &str,
) {
    let describe = || {
        format!(
            "{name}, {}x{}\n{}\npositions {:?}",
            covered.width,
            covered.height,
            picture(covered),
            geometry.positions
        )
    };
    let shapes = shapes(geometry, algorithm, covered);

    assert_eq!(
        first_uncovered_pixel(&shapes, covered),
        None,
        "a solid pixel is not covered: {}",
        describe()
    );

    let vertices = geometry.positions.len() / 3;
    let inside = |p: &[f32]| p[0].abs() <= 0.5 + 1e-6 && p[1].abs() <= 0.5 + 1e-6;

    match algorithm {
        Algorithm::ConvexHull { vertices: asked } => {
            assert!(
                vertices <= asked.max(3),
                "{vertices} vertices were made: {}",
                describe()
            );

            // triangles always go outside
            if stay_inside && asked > 3 {
                assert!(
                    geometry.positions.chunks_exact(3).all(inside),
                    "the polygon leaves its frame: {}",
                    describe()
                );
            }
        }
        Algorithm::StackedQuads { quads, split } => {
            if let Split::Grid { .. } = split {
                assert_eq!(vertices, quads * 4, "{}", describe());
            } else {
                assert!(vertices <= quads * 4, "{}", describe());
            }

            assert!(
                geometry.positions.chunks_exact(3).all(inside),
                "the quads leave their frame: {}",
                describe()
            );
        }
    }
}

#[test]
fn every_geometry_covers_its_solid_pixels_and_stays_in_its_frame() {
    let mut seed = 31;
    let mut checked = 0;

    for round in 0..300 {
        // small sprites find the corner cases, larger ones the long chains of collapses
        let limit = if round % 10 == 0 { 90 } else { 26 };
        let width = 1 + below(&mut seed, limit);
        let height = 1 + below(&mut seed, limit);
        let sprite = Sprite::random(&mut seed, width, height);
        let next = Sprite::random(&mut seed, width, height);

        let scanned = sprite.extents(&mut seed);
        let scanned_next = next.extents(&mut seed);
        let frame = (width as f64, height as f64);

        for padding in [0, 1, 3] {
            for merged in [false, true] {
                // as the command line and the package do it
                let mut extents = scanned.clone();
                if merged {
                    merge_extents(&mut extents, &scanned_next);
                }
                let extents = pad_extents(&extents, width, padding);
                let covered = sprite.grown(merged.then_some(&next), padding);
                let rows = solid_rows(std::slice::from_ref(&extents));

                for (name, algorithm, stay_inside, quad_shape) in algorithms(rows) {
                    let settings = Settings {
                        algorithm,
                        stay_inside,
                        padding,
                        quad_shape,
                        ..Settings::default()
                    };
                    let geometry = bake_extents(&extents, width, settings, frame, (1, 1), (0, 0));

                    check(
                        &geometry,
                        algorithm,
                        stay_inside,
                        &covered,
                        &format!("{name}, padding {padding}, merged {merged}"),
                    );
                    checked += 1;
                }
            }

            // the two sprites as the frames of a flipbook, cut on the same rows
            let frames = [
                pad_extents(&scanned, width, padding),
                pad_extents(&scanned_next, width, padding),
            ];
            let grown = [sprite.grown(None, padding), next.grown(None, padding)];

            for quads in [1, 2, 3, 5, 8] {
                for shape in [QuadShape::Rectangle, QuadShape::Trapezoid] {
                    let cuts = get_shared_cuts(&frames, width, quads, shape);

                    assert_eq!(cuts.len(), quads + 1);
                    assert!(cuts.windows(2).all(|rows| rows[0] <= rows[1]));

                    for (extents, covered) in frames.iter().zip(&grown) {
                        let geometry = bake_quads(
                            &get_quads_at(extents, width, &cuts, shape),
                            frame,
                            (1, 1),
                            (0, 0),
                        );

                        check(
                            &geometry,
                            Algorithm::StackedQuads {
                                quads,
                                split: Split::Grid { rows: None },
                            },
                            true,
                            covered,
                            &format!("{quads} quads on shared rows {cuts:?}, {shape:?}"),
                        );
                        checked += 1;
                    }
                }
            }
        }
    }

    assert!(checked > 100_000);
}

#[test]
fn sprites_with_more_rows_than_there_are_cuts_to_try_are_covered() {
    let mut seed = 32;

    for _ in 0..12 {
        let width = 1 + below(&mut seed, 40);
        let height = 257 + below(&mut seed, 500);
        let sprite = Sprite::random(&mut seed, width, height);
        let extents = sprite.extents(&mut seed);

        for quads in [1, 3, 8] {
            for quad_shape in [QuadShape::Rectangle, QuadShape::Trapezoid] {
                let algorithm = Algorithm::StackedQuads {
                    quads,
                    split: Split::Optimal,
                };
                let settings = Settings {
                    algorithm,
                    quad_shape,
                    ..Settings::default()
                };
                let geometry = bake_extents(
                    &extents,
                    width,
                    settings,
                    (width as f64, height as f64),
                    (1, 1),
                    (0, 0),
                );

                check(
                    &geometry,
                    algorithm,
                    true,
                    &sprite,
                    &format!("{quads} quads, {quad_shape:?}"),
                );
            }
        }
    }
}
