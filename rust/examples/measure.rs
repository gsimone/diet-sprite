//! The yardstick of the geometry algorithms: bakes every frame of the atlases of the demo with a
//! range of settings and prints, for each, how much is drawn for every solid pixel and how long it
//! takes.
//!
//! ```text
//! cargo run --release --example measure -- [assets] [--dump FILE] [--compare FILE] [--only TEXT] [--fast]
//! ```
//!
//! - `assets` is the folder of the images, `../app/assets` by default
//! - `--dump` writes the area of the geometry of every frame and a hash of its buffers, to compare
//!   a later run against
//! - `--compare` reads such a file and adds columns: the frames whose geometry got larger, by how
//!   many pixels for the worst of them, the overdraw there was, and the frames whose buffers are
//!   not the same to the last bit
//! - `--only` keeps the lines whose asset or setting contains a text
//! - `--fast` skips the timings
//!
//! Overdraw is the area of the geometries of an atlas over the number of its solid pixels: 1 is a
//! geometry that draws nothing but the sprite. "worst" is the same for the frame where it is the
//! highest. "bake ms" is the time to make every geometry of the atlas from its pixels, and
//! "geom ms" the part of it that is spent after the pixels were scanned.

use diet_sprite_bake::{
    bake_extents, bake_quads, count_solid, get_quads_at, get_shared_cuts, merge_extents,
    pad_extents, scan_row_extents, solid_rows, Algorithm, Filter, Geometry, Pixels, QuadShape,
    RowExtents, Settings, Split,
};
use std::collections::HashMap;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;

struct Image {
    data: Vec<u8>,
    width: usize,
    height: usize,
}

fn decode(path: &Path) -> Image {
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::normalize_to_color8());

    let mut reader = decoder.read_info().expect("a png image");
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).expect("a frame");
    let pixels = (info.width * info.height) as usize;

    let data = match info.color_type {
        png::ColorType::Rgba => {
            buffer.truncate(pixels * 4);
            buffer
        }
        png::ColorType::Rgb => buffer[..pixels * 3]
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buffer[..pixels * 2]
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buffer[..pixels]
            .iter()
            .flat_map(|&g| [g, g, g, 255])
            .collect(),
        png::ColorType::Indexed => panic!("indexed colors were not expanded"),
    };

    Image {
        data,
        width: info.width as usize,
        height: info.height as usize,
    }
}

/// An atlas of the demo and how it is cut in frames there.
struct Asset {
    name: &'static str,
    file: &'static str,
    slices: (usize, usize),
    filter: Filter,
    threshold: f64,
}

const ASSETS: &[Asset] = &[
    Asset {
        name: "cloud 1x1",
        file: "cloud.png",
        slices: (1, 1),
        filter: Filter::Alpha,
        threshold: 0.01,
    },
    Asset {
        name: "smoke 1x1",
        file: "smoke.png",
        slices: (1, 1),
        filter: Filter::Alpha,
        threshold: 0.1,
    },
    Asset {
        name: "explosion 5x5",
        file: "explosion.png",
        slices: (5, 5),
        filter: Filter::Alpha,
        threshold: 0.01,
    },
    Asset {
        name: "splos 8x8",
        file: "splos.png",
        slices: (8, 8),
        filter: Filter::Alpha,
        threshold: 0.5,
    },
    Asset {
        name: "impostor 16x16",
        file: "impostor.png",
        slices: (16, 16),
        filter: Filter::Alpha,
        threshold: 0.5,
    },
    Asset {
        name: "depth 16x16",
        file: "depth_1.png",
        slices: (16, 16),
        filter: Filter::Alpha,
        threshold: 0.5,
    },
    // the whole atlas as one tall sprite, for what depends on the number of rows
    Asset {
        name: "impostor 1x1",
        file: "impostor.png",
        slices: (1, 1),
        filter: Filter::Alpha,
        threshold: 0.5,
    },
    Asset {
        name: "depth 1x1",
        file: "depth_1.png",
        slices: (1, 1),
        filter: Filter::Alpha,
        threshold: 0.5,
    },
];

/// What is baked: an algorithm and the options that change what it has to cover.
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    algorithm: Algorithm,
    stay_inside: bool,
    padding: usize,
    shape: QuadShape,
    /// The geometry of a frame covers the next one as well
    cover_next: bool,
    /// The grid is over the rows that the frames use, as the command line does it
    grid_over_solid_rows: bool,
    /// Every frame is cut on the same rows, picked for all of them at once
    shared_cuts: bool,
}

fn cases() -> Vec<Case> {
    let hull = |name, vertices| Case {
        name,
        algorithm: Algorithm::ConvexHull { vertices },
        stay_inside: true,
        padding: 0,
        shape: QuadShape::Rectangle,
        cover_next: false,
        grid_over_solid_rows: false,
        shared_cuts: false,
    };
    let quads = |name, quads, split| Case {
        name,
        algorithm: Algorithm::StackedQuads { quads, split },
        stay_inside: true,
        padding: 0,
        shape: QuadShape::Rectangle,
        cover_next: false,
        grid_over_solid_rows: matches!(split, Split::Grid { .. }),
        shared_cuts: false,
    };
    let leaning = |name, count, split| Case {
        shape: QuadShape::Trapezoid,
        ..quads(name, count, split)
    };
    let grid = Split::Grid { rows: None };

    vec![
        hull("hull 3", 3),
        hull("hull 4", 4),
        hull("hull 5", 5),
        hull("hull 6", 6),
        hull("hull 8", 8),
        hull("hull 12", 12),
        // as many vertices as 4 and 8 stacked quads
        hull("hull 16", 16),
        hull("hull 32", 32),
        Case {
            stay_inside: false,
            ..hull("hull 4 outside", 4)
        },
        Case {
            stay_inside: false,
            ..hull("hull 8 outside", 8)
        },
        Case {
            padding: 2,
            ..hull("hull 8 pad 2", 8)
        },
        Case {
            cover_next: true,
            ..hull("hull 8 +next", 8)
        },
        quads("quads 2 optimal", 2, Split::Optimal),
        quads("quads 4 optimal", 4, Split::Optimal),
        quads("quads 8 optimal", 8, Split::Optimal),
        quads("quads 16 optimal", 16, Split::Optimal),
        // a quad for every row: what no stack of quads can do better than
        quads("quads 4096 optimal", 4096, Split::Optimal),
        quads("quads 8 uniform", 8, Split::Uniform),
        quads("quads 4 grid", 4, grid),
        quads("quads 8 grid", 8, grid),
        quads("quads 16 grid", 16, grid),
        Case {
            cover_next: true,
            ..quads("quads 8 optimal +next", 8, Split::Optimal)
        },
        Case {
            cover_next: true,
            ..quads("quads 8 grid +next", 8, grid)
        },
        leaning("traps 2 optimal", 2, Split::Optimal),
        leaning("traps 4 optimal", 4, Split::Optimal),
        leaning("traps 8 optimal", 8, Split::Optimal),
        leaning("traps 16 optimal", 16, Split::Optimal),
        leaning("traps 8 uniform", 8, Split::Uniform),
        leaning("traps 4 grid", 4, grid),
        leaning("traps 8 grid", 8, grid),
        leaning("traps 16 grid", 16, grid),
        Case {
            padding: 2,
            ..leaning("traps 8 optimal pad 2", 8, Split::Optimal)
        },
        Case {
            cover_next: true,
            ..leaning("traps 8 optimal +next", 8, Split::Optimal)
        },
        Case {
            cover_next: true,
            ..leaning("traps 8 grid +next", 8, grid)
        },
        Case {
            shared_cuts: true,
            ..quads("quads 4 shared", 4, grid)
        },
        Case {
            shared_cuts: true,
            ..quads("quads 8 shared", 8, grid)
        },
        Case {
            shared_cuts: true,
            ..quads("quads 16 shared", 16, grid)
        },
        Case {
            shared_cuts: true,
            cover_next: true,
            ..quads("quads 8 shared +next", 8, grid)
        },
        Case {
            shared_cuts: true,
            ..leaning("traps 4 shared", 4, grid)
        },
        Case {
            shared_cuts: true,
            ..leaning("traps 8 shared", 8, grid)
        },
        Case {
            shared_cuts: true,
            ..leaning("traps 16 shared", 16, grid)
        },
        Case {
            shared_cuts: true,
            cover_next: true,
            ..leaning("traps 8 shared +next", 8, grid)
        },
    ]
}

struct Atlas<'a> {
    image: &'a Image,
    asset: &'a Asset,
    /// The size of a frame in whole pixels
    width: usize,
    height: usize,
}

impl Atlas<'_> {
    fn frames(&self) -> usize {
        self.asset.slices.0 * self.asset.slices.1
    }

    /// The pixels of a frame. An atlas that doesn't divide in whole pixels is cut where the frames
    /// start, each one losing the fraction of a pixel at its end.
    fn pixels(&self, i: usize) -> Pixels<'_> {
        let (columns, rows) = self.asset.slices;

        Pixels {
            data: &self.image.data,
            stride: self.image.width,
            x: (i % columns) * self.image.width / columns,
            y: (i / columns) * self.image.height / rows,
            width: self.width,
            height: self.height,
        }
    }

    fn settings(&self, case: &Case) -> Settings {
        Settings {
            filter: self.asset.filter,
            threshold: self.asset.threshold,
            algorithm: case.algorithm,
            stay_inside: case.stay_inside,
            padding: case.padding,
            quad_shape: case.shape,
            ..Settings::default()
        }
    }

    fn scan(&self, case: &Case) -> Vec<RowExtents> {
        let settings = self.settings(case);

        (0..self.frames())
            .map(|i| {
                let extents = scan_row_extents(&self.pixels(i), &settings);
                pad_extents(&extents, self.width, case.padding)
            })
            .collect()
    }

    /// The geometry of every frame, from what is solid in each.
    fn bake(&self, case: &Case, scanned: &[RowExtents]) -> Vec<Geometry> {
        let mut settings = self.settings(case);

        if let (
            true,
            Algorithm::StackedQuads {
                quads,
                split: Split::Grid { .. },
            },
        ) = (case.grid_over_solid_rows, case.algorithm)
        {
            settings.algorithm = Algorithm::StackedQuads {
                quads,
                split: Split::Grid {
                    rows: solid_rows(scanned),
                },
            };
        }

        let frames = scanned.len();
        let cuts = match case.algorithm {
            Algorithm::StackedQuads { quads, .. } if case.shared_cuts => {
                get_shared_cuts(scanned, self.width, quads, case.shape)
            }
            _ => Vec::new(),
        };

        (0..frames)
            .map(|i| {
                let merged;
                let extents = if case.cover_next && frames > 1 {
                    merged = {
                        let mut extents = scanned[i].clone();
                        merge_extents(&mut extents, &scanned[(i + 1) % frames]);
                        extents
                    };
                    &merged
                } else {
                    &scanned[i]
                };

                let frame = (self.width as f64, self.height as f64);
                let indices = (i % self.asset.slices.0, i / self.asset.slices.0);

                if case.shared_cuts {
                    let quads = get_quads_at(extents, self.width, &cuts, case.shape);

                    return bake_quads(&quads, frame, self.asset.slices, indices);
                }

                bake_extents(
                    extents,
                    self.width,
                    settings,
                    frame,
                    self.asset.slices,
                    indices,
                )
            })
            .collect()
    }
}

/// The area of the triangles of a geometry, in pixels of its frame.
fn area(geometry: &Geometry, width: usize, height: usize) -> f64 {
    let at = |i: u32| {
        let p = &geometry.positions[i as usize * 3..];
        (p[0] as f64 * width as f64, p[1] as f64 * height as f64)
    };

    geometry
        .index
        .chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
            ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0
        })
        .sum()
}

/// A number that changes with any bit of the buffers of a geometry.
fn hash(geometry: &Geometry) -> u64 {
    let positions = geometry.positions.iter().map(|v| v.to_bits());
    let uvs = geometry.uv.iter().map(|v| v.to_bits());
    let mut hash = 0xcbf29ce484222325u64;

    for word in positions.chain(uvs).chain(geometry.index.iter().copied()) {
        for byte in word.to_le_bytes() {
            hash = (hash ^ byte as u64).wrapping_mul(0x100000001b3);
        }
    }

    hash
}

/// The median time of a call in milliseconds, over at least 5 calls and 250ms.
fn time<T>(mut f: impl FnMut() -> T) -> f64 {
    black_box(f());

    let mut times = Vec::new();
    let begin = Instant::now();

    while times.len() < 5 || (begin.elapsed().as_millis() < 250 && times.len() < 2000) {
        let start = Instant::now();
        black_box(f());
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }

    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times[times.len() / 2]
}

fn main() {
    let mut assets = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/assets"));
    let (mut dump, mut compare, mut only, mut fast) = (None, None, None, false);

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dump" => dump = args.next(),
            "--compare" => compare = args.next(),
            "--only" => only = args.next(),
            "--fast" => fast = true,
            _ => assets = PathBuf::from(arg),
        }
    }

    // asset, setting, frame -> area, hash
    let before: Option<HashMap<(String, String, usize), (f64, u64)>> = compare.map(|path| {
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{path}: {e}"))
            .lines()
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                (
                    (
                        fields[0].to_string(),
                        fields[1].to_string(),
                        fields[2].parse().unwrap(),
                    ),
                    (
                        fields[3].parse().unwrap(),
                        fields.get(4).map_or(0, |hash| hash.parse().unwrap()),
                    ),
                )
            })
            .collect()
    });
    let mut dumped = String::new();

    println!(
        "{:<15} {:<22} {:>6} {:>6} {:>9} {:>8} {:>9} {:>9}{}",
        "asset",
        "setting",
        "frames",
        "verts",
        "overdraw",
        "worst",
        "bake ms",
        "geom ms",
        if before.is_some() {
            "   larger   by px    before  changed"
        } else {
            ""
        }
    );

    for asset in ASSETS {
        let image = decode(&assets.join(asset.file));
        let atlas = Atlas {
            image: &image,
            asset,
            width: image.width / asset.slices.0,
            height: image.height / asset.slices.1,
        };
        let solid: Vec<usize> = (0..atlas.frames())
            .map(|i| count_solid(&atlas.pixels(i), &atlas.settings(&cases()[0])))
            .collect();
        let total_solid: usize = solid.iter().sum();

        println!(
            "# {}: {}x{} in {} frames of {}x{}, {:.1}% solid",
            asset.name,
            image.width,
            image.height,
            atlas.frames(),
            atlas.width,
            atlas.height,
            100.0 * total_solid as f64 / (atlas.frames() * atlas.width * atlas.height) as f64
        );

        for case in cases() {
            if only
                .as_ref()
                .is_some_and(|only| !asset.name.contains(only) && !case.name.contains(only))
            {
                continue;
            }

            let scanned = atlas.scan(&case);
            let geometries = atlas.bake(&case, &scanned);
            let areas: Vec<f64> = geometries
                .iter()
                .map(|g| area(g, atlas.width, atlas.height))
                .collect();

            let vertices: usize = geometries.iter().map(|g| g.positions.len() / 3).sum();
            let overdraw = areas.iter().sum::<f64>() / total_solid.max(1) as f64;
            let worst = areas
                .iter()
                .zip(&solid)
                .filter(|(_, &solid)| solid > 0)
                .map(|(area, &solid)| area / solid as f64)
                .fold(0.0, f64::max);

            let (bake_ms, geometry_ms) = if fast {
                (0.0, 0.0)
            } else {
                (
                    time(|| atlas.bake(&case, &atlas.scan(&case))),
                    time(|| atlas.bake(&case, &scanned)),
                )
            };

            let mut line = format!(
                "{:<15} {:<22} {:>6} {:>6.1} {:>9.4} {:>8.3} {:>9.3} {:>9.3}",
                asset.name,
                case.name,
                areas.len(),
                vertices as f64 / areas.len() as f64,
                overdraw,
                worst,
                bake_ms,
                geometry_ms
            );

            let hashes: Vec<u64> = geometries.iter().map(hash).collect();

            for (frame, area) in areas.iter().enumerate() {
                dumped.push_str(&format!(
                    "{}\t{}\t{frame}\t{area}\t{}\n",
                    asset.name, case.name, hashes[frame]
                ));
            }

            if let Some(before) = &before {
                let key = |frame| (asset.name.to_string(), case.name.to_string(), frame);
                let known: Vec<(f64, f64)> = areas
                    .iter()
                    .enumerate()
                    .filter_map(|(frame, &area)| Some((area, before.get(&key(frame))?.0)))
                    .collect();
                let changed = hashes
                    .iter()
                    .enumerate()
                    .filter(|(frame, &hash)| {
                        before
                            .get(&key(*frame))
                            .is_some_and(|&(_, was)| was != 0 && was != hash)
                    })
                    .count();

                if known.is_empty() {
                    line.push_str("      new");
                } else {
                    // more than what 32 bit positions lose
                    let larger = known.iter().filter(|(now, was)| now > &(was + 1e-2));
                    let by = known.iter().map(|(now, was)| now - was).fold(0.0, f64::max);
                    let was = known.iter().map(|k| k.1).sum::<f64>() / total_solid.max(1) as f64;

                    line.push_str(&format!(
                        " {:>8} {:>7.2} {:>9.4} {:>8}",
                        larger.count(),
                        by,
                        was,
                        changed
                    ));
                }
            }

            println!("{line}");
        }
    }

    if let Some(path) = dump {
        std::fs::write(&path, dumped).unwrap_or_else(|e| panic!("{path}: {e}"));
    }
}
