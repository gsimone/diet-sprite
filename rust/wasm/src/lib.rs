//! The geometry generation of diet-sprite for the browser.
//!
//! There are no generated bindings: the page writes the pixels of a frame in the memory of the
//! module, calls a few functions with numbers, and reads the buffers of the geometry back.
//!
//! A sprite is made in steps, so that it can be made of more than one frame:
//!
//! ```text
//! begin(width, height)             a new sprite, with nothing in it
//! input(length) -> pointer         where to write the pixels of a frame, as RGBA
//! add_pixels(filter, threshold, transparent color)
//!                                  what is solid in those pixels is added to the sprite
//! bake(...) -> vertex count        the geometry around everything that was added
//! positions(), uvs(), indices()    where to read it
//! ```
//!
//! The frames of a flipbook can share the rows where their stacked quads are cut. Each frame is
//! then a sprite that is set aside once its pixels were added, and the rows are found for all of
//! them:
//!
//! ```text
//! begin(width, height)
//! input, add_pixels, keep()        for every frame
//! shared_cuts(...) -> pointer      the rows, one more than there are quads
//! ```
//!
//! To cut a sprite on rows, they are written where `cuts(length)` says before it is baked.

use diet_sprite_bake::{
    bake_extents, bake_quads, get_quads_at, get_shared_cuts, merge_extents, pad_extents,
    scan_row_extents, solid_rows, Algorithm, Filter, Geometry, Pixels, QuadShape, RowExtents,
    Settings, Split,
};
use std::cell::UnsafeCell;

struct State {
    input: Vec<u8>,
    width: usize,
    height: usize,
    /// What is solid in the frames added so far
    extents: Option<RowExtents>,
    /// The sprites that were set aside, each a frame of a flipbook
    frames: Vec<RowExtents>,
    /// The rows where quads are cut: the ones `shared_cuts` found, or the ones that were written
    cuts: Vec<i32>,
    geometry: Geometry,
    /// The rows found by the last call to `solid_rows`
    rows: Option<(usize, usize)>,
}

/// The one state there is. A module has a single thread and none of its functions calls another
/// while it holds the state, so there is never more than one reference to it.
struct Shared(UnsafeCell<State>);

unsafe impl Sync for Shared {}

static STATE: Shared = Shared(UnsafeCell::new(State {
    input: Vec::new(),
    width: 0,
    height: 0,
    extents: None,
    frames: Vec::new(),
    cuts: Vec::new(),
    geometry: Geometry {
        positions: Vec::new(),
        uv: Vec::new(),
        index: Vec::new(),
        area_reduction: 0.0,
    },
    rows: None,
}));

impl Shared {
    fn with_borrow_mut<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        // SAFETY: see `Shared`
        f(unsafe { &mut *self.0.get() })
    }

    fn with_borrow<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        // SAFETY: see `Shared`
        f(unsafe { &*self.0.get() })
    }
}

/// Starts a sprite of a size in pixels, with nothing in it.
#[no_mangle]
pub extern "C" fn begin(width: usize, height: usize) {
    STATE.with_borrow_mut(|state| {
        state.width = width;
        state.height = height;
        state.extents = None;
        state.frames.clear();
    });
}

fn shape(quad_shape: u32) -> QuadShape {
    if quad_shape == 1 {
        QuadShape::Trapezoid
    } else {
        QuadShape::Rectangle
    }
}

/// A sprite that no pixels were added to.
fn empty(height: usize) -> RowExtents {
    RowExtents {
        left: vec![-1; height],
        right: vec![-1; height],
    }
}

/// Sets the sprite aside as a frame of a flipbook, and starts another one with nothing in it.
#[no_mangle]
pub extern "C" fn keep() {
    STATE.with_borrow_mut(|state| {
        let sprite = state.extents.take().unwrap_or_else(|| empty(state.height));

        state.frames.push(sprite);
    });
}

/// Finds the rows where to cut every frame that was set aside in `count` quads, for the quads
/// of all of them to be the smallest: the same rows for every frame, see `get_shared_cuts`.
/// With `cover_next`, each frame is cut as a sprite that covers the frame after it as well, the
/// first one following the last.
///
/// Returns where to read the rows, `count + 1` of them and never fewer than 2. They are the
/// ones the next sprite is cut on when it is baked with `split` 3.
#[no_mangle]
pub extern "C" fn shared_cuts(
    count: usize,
    quad_shape: u32,
    padding: usize,
    cover_next: u32,
) -> *const i32 {
    STATE.with_borrow_mut(|state| {
        let frames = &state.frames;
        let sprites: Vec<RowExtents> = (0..frames.len())
            .map(|i| {
                let mut sprite = frames[i].clone();

                if cover_next != 0 {
                    merge_extents(&mut sprite, &frames[(i + 1) % frames.len()]);
                }

                pad_extents(&sprite, state.width, padding)
            })
            .collect();

        state.cuts = get_shared_cuts(&sprites, state.width, count, shape(quad_shape));
        state.cuts.as_ptr()
    })
}

/// Where to write the rows that the sprite is cut on when it is baked with `split` 3, from the
/// first to the last. The address is only good until the next call.
#[no_mangle]
pub extern "C" fn cuts(length: usize) -> *mut i32 {
    STATE.with_borrow_mut(|state| {
        state.cuts.resize(length, 0);
        state.cuts.as_mut_ptr()
    })
}

/// Where to write the pixels of a frame. The address is only good until the next call.
#[no_mangle]
pub extern "C" fn input(length: usize) -> *mut u8 {
    STATE.with_borrow_mut(|state| {
        state.input.resize(length, 0);
        state.input.as_mut_ptr()
    })
}

/// Adds what is solid in the pixels that were written to the sprite.
///
/// `filter` is 0 for alpha, 1 for luminance, 2 for value. `transparent_color` is a color that is
/// never solid as 0xRRGGBB, or -1 for none.
#[no_mangle]
pub extern "C" fn add_pixels(filter: u32, threshold: f64, transparent_color: i32) {
    STATE.with_borrow_mut(|state| {
        let settings = Settings {
            filter: match filter {
                1 => Filter::Luminance,
                2 => Filter::Value,
                _ => Filter::Alpha,
            },
            threshold,
            transparent_color: (transparent_color >= 0).then(|| {
                let color = transparent_color as u32;
                [(color >> 16) as u8, (color >> 8) as u8, color as u8]
            }),
            ..Settings::default()
        };
        let pixels = Pixels {
            data: &state.input,
            stride: state.width,
            x: 0,
            y: 0,
            width: state.width,
            height: state.height,
        };
        let extents = scan_row_extents(&pixels, &settings);

        match &mut state.extents {
            Some(sprite) => merge_extents(sprite, &extents),
            None => state.extents = Some(extents),
        }
    });
}

/// Finds the rows of the sprite that have solid pixels, with the padding of the geometry.
/// Returns the first of them, or -1 when there is none, and `solid_rows_end` gives where they stop.
#[no_mangle]
pub extern "C" fn solid_rows_start(padding: usize) -> i32 {
    STATE.with_borrow_mut(|state| {
        state.rows = state
            .extents
            .as_ref()
            .and_then(|extents| solid_rows(&[pad_extents(extents, state.width, padding)]));

        state.rows.map_or(-1, |rows| rows.0 as i32)
    })
}

#[no_mangle]
pub extern "C" fn solid_rows_end() -> i32 {
    STATE.with_borrow(|state| state.rows.map_or(-1, |rows| rows.1 as i32))
}

/// Makes the geometry around the sprite and returns its number of vertices.
///
/// `algorithm` is 0 for a convex polygon of `count` vertices, 1 for `count` stacked quads.
/// `split` is 0 for optimal, 1 for uniform, 2 for grid, over the rows from `grid_top` to
/// `grid_bottom` or over the whole height when `grid_top` is -1. It is 3 for a quad between
/// each of the rows of `cuts` and the next, whatever `count` is. `quad_shape` is 0 for quads
/// that are rectangles, 1 for quads whose left and right sides lean to follow the sprite. The
/// frame is the size that positions are a fraction of, and the last four say where it is in its
/// flipbook, for the uvs.
#[no_mangle]
pub extern "C" fn bake(
    algorithm: u32,
    count: usize,
    split: u32,
    quad_shape: u32,
    grid_top: i32,
    grid_bottom: i32,
    stay_inside: u32,
    padding: usize,
    frame_width: f64,
    frame_height: f64,
    columns: usize,
    rows: usize,
    column: usize,
    row: usize,
) -> usize {
    STATE.with_borrow_mut(|state| {
        let nothing = empty(state.height);
        let extents = pad_extents(
            state.extents.as_ref().unwrap_or(&nothing),
            state.width,
            padding,
        );
        let height = state.height as i32;
        // the rows that are given are put back in the sprite, each at or after the one before
        let mut last = 0;
        let mut within = |y: i32| {
            last = y.clamp(last, height);
            last
        };

        if algorithm == 1 && split == 3 {
            let cuts: Vec<i32> = state.cuts.iter().map(|&y| within(y)).collect();

            state.geometry = bake_quads(
                &get_quads_at(&extents, state.width, &cuts, shape(quad_shape)),
                (frame_width, frame_height),
                (columns, rows),
                (column, row),
            );

            return state.geometry.positions.len() / 3;
        }

        let settings = Settings {
            algorithm: if algorithm == 1 {
                Algorithm::StackedQuads {
                    quads: count,
                    split: match split {
                        1 => Split::Uniform,
                        2 => Split::Grid {
                            rows: (grid_top >= 0)
                                .then(|| (within(grid_top) as usize, within(grid_bottom) as usize)),
                        },
                        _ => Split::Optimal,
                    },
                }
            } else {
                Algorithm::ConvexHull { vertices: count }
            },
            stay_inside: stay_inside != 0,
            quad_shape: shape(quad_shape),
            ..Settings::default()
        };

        state.geometry = bake_extents(
            &extents,
            state.width,
            settings,
            (frame_width, frame_height),
            (columns, rows),
            (column, row),
        );

        state.geometry.positions.len() / 3
    })
}

/// Three numbers for every vertex: x, y and 0.
#[no_mangle]
pub extern "C" fn positions() -> *const f32 {
    STATE.with_borrow(|state| state.geometry.positions.as_ptr())
}

/// Two numbers for every vertex.
#[no_mangle]
pub extern "C" fn uvs() -> *const f32 {
    STATE.with_borrow(|state| state.geometry.uv.as_ptr())
}

/// Three vertices for every triangle.
#[no_mangle]
pub extern "C" fn indices() -> *const u32 {
    STATE.with_borrow(|state| state.geometry.index.as_ptr())
}

#[no_mangle]
pub extern "C" fn index_count() -> usize {
    STATE.with_borrow(|state| state.geometry.index.len())
}

/// The share of the frame that the geometry doesn't cover, from 0 to 1.
#[no_mangle]
pub extern "C" fn area_reduction() -> f64 {
    STATE.with_borrow(|state| state.geometry.area_reduction)
}
