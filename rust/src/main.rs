//! The command line of diet-sprite: bakes the geometry of sprites offline.

use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use diet_sprite_bake::{
    bake, bake_extents, bake_quads, count_solid, extreme_points, get_quads_at, get_shared_cuts,
    get_stacked_bands, make_hull, merge_extents, min_alpha, pad_extents, scan_row_extents,
    scan_row_extents_alpha, simplify_convex_hull_within, solid_rows, Algorithm, Bounds, Filter,
    Geometry, Pixels, QuadShape, RowExtents, Settings, Split, Strips,
};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::hint::black_box;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "diet-sprite",
    version,
    about = "Bakes tight geometry around the solid pixels of sprites, to draw fewer transparent pixels.",
    after_help = "Run `diet-sprite bake -h` for the options of a bake on a page, and `diet-sprite bake \
                  --help` for what each of them does, examples, what is written and the exit \
                  status."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Bake the geometry of images into .json or .strips files
    Bake(BakeArgs),
    /// Print what a .strips file contains, as JSON
    Inspect {
        /// A file written by `bake --format strips`
        file: PathBuf,
    },
    /// Time the baking of the demo sprites
    #[command(hide = true)]
    Bench {
        assets: PathBuf,
        out: Option<PathBuf>,
    },
    /// Time each step of the convex polygon
    #[command(hide = true)]
    Profile {
        image: PathBuf,
        columns: usize,
        rows: usize,
        threshold: f64,
    },
    /// Write the pixels of an image as raw RGBA
    #[command(hide = true)]
    Dump { image: PathBuf, out: PathBuf },
}

const BAKE_EXAMPLES: &str = "\
Examples:
  Every image of a folder, as convex polygons of 8 vertices:
    diet-sprite bake sprites/ --out baked/

  The folders inside it too. sprites/fx/fire.png is written to baked/fx/fire.json:
    diet-sprite bake sprites/ --recursive --out baked/

  Sprites and flipbooks together, the frames of each read from its name:
  explosion_8x8.png is cut in 8 columns and 8 rows, cloud.png is a single sprite:
    diet-sprite bake sprites/ --recursive --slices name --out baked/

  Other options for some of the images, from a file (see \"Options per image\"):
    diet-sprite bake sprites/ --recursive --overrides sprites/bake.txt --out baked/

  A tree, as 6 stacked quads with a pixel around it for texture filtering:
    diet-sprite bake palm.png --algorithm quads --quads 6 --padding 1

  Every frame of a 16x16 flipbook that blends between frames:
    diet-sprite bake smoke.png --slices 16x16 --cover-next-frame

  The same flipbook as a small binary table, two numbers per quad:
    diet-sprite bake smoke.png --slices 16x16 --format strips
    diet-sprite inspect smoke.strips

  A flipbook as stacked quads that are cut on the same rows in every frame, picked where they
  leave the least to draw, with sides that lean to follow the sprite:
    diet-sprite bake smoke.png --slices 16x16 --algorithm quads --split shared --quad-shape trapezoid

  The same quads as a table, which is then in the second version of the format:
    diet-sprite bake smoke.png --slices 16x16 --format strips --split shared --quad-shape trapezoid

  Look at what was baked. Writes previews/smoke.preview.png: the image, the frames it was cut
  in and the geometry of each frame drawn over it:
    diet-sprite bake smoke.png --slices 16x16 --preview previews/

  What a call would write, without writing it:
    diet-sprite bake sprites/ --recursive --out baked/ --dry-run

  The same to fail a build when the baked files are not the ones of the images and options:
    diet-sprite bake sprites/ --recursive --out baked/ --check

  For another program to read what happened:
    diet-sprite bake sprites/ --out baked/ --json

Options per image:
  The file of --overrides has a rule per line: a pattern, then the options that the images it
  matches get. They are the options listed under \"Options of an image\", written as on the
  command line:

    # sprites/bake.txt
    *_8x8.png       --slices 8x8
    fx/smoke.png    --slices 16x16 --cover-next-frame --threshold 0.1
    trees/**        --algorithm quads --quads 6 --padding 1

  A pattern without a / is the name of an image, in any folder. With a /, it is the path of
  the image from the folder of the file. * stands for any part of a name, ? for one character
  and ** for any folders. A pattern with spaces goes between quotes, a line that starts with
  # is a comment.

  An image starts from the options of the command line, then gets the ones of every rule that
  matches it, from the first line to the last: an option that is given again replaces the one
  before. A rule can turn --accumulate, --cover-next-frame and --no-stay-inside on, not off.
  A rule that picks another shape (--algorithm, --format) drops the options that were for the
  shape before, like --vertices or --quad-shape. A rule that matches no image is reported as a
  warning.

Solid pixels:
  Colors are read as the canvas of a browser gives them, which is where the diet-sprite library
  reads its pixels, so that both find the same solid pixels. A pixel that is fully transparent
  has no color: its red, green and blue are 0, whatever a program that paints left under it.
  A pixel that is partly transparent has its colors multiplied by its alpha, rounded, and
  divided back: nothing to see for most, but a very faint pixel keeps little of its color.
  This is for --filter luminance, --filter value and --transparent-color. --filter alpha reads
  the alpha of the file, the same everywhere.

  Fully transparent and fully opaque pixels are exactly as in a browser. For the others, a
  browser can round a color one step of 255 away from what is read here, as Chrome does for
  a few of them: a pixel that is that close to the threshold can be solid here and not in a
  page, or the other way around.

Files:
  One file per image, named after it: explosion.png gives explosion.json, or explosion.strips.
  Without --out they are written next to their image. With --out, the images of a folder that
  was given keep the path they have inside it, and an image that was given on its own is
  written at the root. A folder stands for its .png files, in the order of their names; the
  previews that --preview wrote (*.preview.png) and the folders that start with a dot are left
  out. An image that is given twice is baked once.

  A .json file has, for every frame, the positions (x, y, z from -0.5 to 0.5), the uvs, the
  triangle indices and the share of the area saved. Before them, what was baked: with --split
  grid \"gridRows\", the rows of a frame that the quads share, and with --split shared \"cuts\",
  the row where each quad starts and the one where the last ends, the same for every frame.
  \"quadShape\" is there when it is \"trapezoid\".

  A .strips file is a table for a vertex shader: a header, then the left and right edge of
  every quad of every frame. It starts with DSQ1, a header of 20 bytes and two numbers per
  quad, for what --format strips bakes on its own: quads of the same height with vertical
  sides. --split shared and --quad-shape trapezoid don't fit in it and take the second
  version, DSQ2: the rows where the quads are cut follow the header, and a trapezoid has four
  numbers, left and right on its top row then on its bottom row. A reader has to know both.
  No number of the header is over 65535: a flipbook of 256x256 frames is refused, not cut.
  `diet-sprite inspect` prints either version as text.

  A file that already has what would be written is left untouched, so that baking again only
  changes the files of the images or options that changed. A file that is in the way and was
  not written by diet-sprite is not replaced without --force. When two images would be written
  to the same file, nothing is baked.

Report:
  A line per image, then the total. \"shape\" is hull, quads or trapezoids, \"saved\" is the
  share of the pixels of the image that its geometry leaves out. \"output\" is the path of the
  file from the folder of --out, or its name next to the image. The last word is what happened
  to the file: new, changed or unchanged. Failures and warnings are written on the standard
  error, and the other images are still baked.

  A warning is also a hint: an image baked as a single sprite that looks like a flipbook, or
  --accumulate and --cover-next-frame on an image that has a single frame.

  With --json, the report is this on the standard output instead. Fields may be added later,
  none is renamed or removed:

    {
      \"baked\": 2,          images that were baked, or would be with --dry-run
      \"failed\": 1,         images that could not be
      \"milliseconds\": 12.3,
      \"dryRun\": false,     true when nothing was written: --dry-run and --check
      \"new\": 1,            files that were not there before
      \"changed\": 0,        files that had something else in them
      \"unchanged\": 1,      files that were left untouched
      \"vertices\": 520,     of every geometry of every image
      \"areaSaved\": 0.61,   the share of the pixels of the baked images left out, up to 1
      \"warnings\": [\"...\"],
      \"images\": [
        {\"image\": \"sprites/fire_8x8.png\", \"output\": \"baked/fire_8x8.strips\",
         \"geometries\": 64, \"vertices\": 512, \"areaSaved\": 0.61, \"slices\": [8, 8],
         \"frameSize\": [128, 128], \"status\": \"new\", \"algorithm\": \"stacked-quads\",
         \"split\": \"shared\", \"quadShape\": \"trapezoid\", \"stripsVersion\": 2,
         \"preview\": \"previews/fire_8x8.preview.png\"},
        {\"image\": \"sprites/notes.png\", \"error\": \"not a png image: ...\"}
      ]
    }

  An image has either \"error\" or the other fields. \"preview\" is only there with --preview,
  \"frameSize\" is in pixels, \"status\" is new, changed or unchanged. \"algorithm\" is
  convex-hull or stacked-quads; \"split\" and \"quadShape\" are only there for stacked quads,
  \"stripsVersion\" (1 or 2) for a .strips file. \"output\" is the whole path of the file.

Exit status:
  0  every image was baked. With --check: every file is there and up to date
  1  some images could not be baked, or there was no image: the others were still baked.
     With --check: a file is missing or would change
  2  the call is wrong and nothing was baked: an option, a line of the file of --overrides,
     or two images that would be written to the same file";

#[derive(Args)]
#[command(
    after_help = "This is the short list. `diet-sprite bake --help` tells what each option and value \
                  does, then has examples and sections on: Options per image (the file of \
                  --overrides), Solid pixels, Files, Report, Exit status.",
    after_long_help = BAKE_EXAMPLES
)]
struct BakeArgs {
    /// Images to bake. A folder stands for the .png files it contains, see --recursive
    #[arg(required = true, value_name = "IMAGE|FOLDER")]
    inputs: Vec<PathBuf>,

    #[command(flatten)]
    image: ImageArgs,

    /// Bake the images of the folders inside a folder too, however deep
    ///
    /// With --out, they keep their folders.
    #[arg(short, long, help_heading = BATCH)]
    recursive: bool,

    /// A file that gives other options to some of the images
    ///
    /// A pattern and its options per line, see "Options per image" below.
    #[arg(long, value_name = "FILE", help_heading = BATCH)]
    overrides: Option<PathBuf>,

    /// Where to write the files [default: next to each image]
    #[arg(short, long, value_name = "FOLDER", help_heading = BATCH)]
    out: Option<PathBuf>,

    /// Write a picture of every image with its geometry drawn over it, in this folder
    ///
    /// As <name>.preview.png, to check a bake without a browser.
    #[arg(long, value_name = "FOLDER", help_heading = BATCH)]
    preview: Option<PathBuf>,

    /// Bake without writing anything, and tell what would be written
    ///
    /// The report tells which files would be new, changed or unchanged, and which images would
    /// fail.
    #[arg(short = 'n', long, help_heading = BATCH)]
    dry_run: bool,

    /// Write nothing, and fail when a file is missing or would change. For CI
    ///
    /// The same call without --check is the one that brings the files up to date. What would be
    /// written is compared with what each file has, byte for byte: a change of the image or of
    /// an option that gives the same file passes. The exit status is 1 when a file is new or
    /// changed in the report, 0 when they are all unchanged. Previews are not checked.
    #[arg(long, help_heading = BATCH)]
    check: bool,

    /// Replace the files that are in the way and were not written by diet-sprite
    ///
    /// Like the .json of another tool next to an image. Without it, these images fail.
    #[arg(long, help_heading = BATCH)]
    force: bool,

    /// Print the report as JSON on the standard output, instead of a line per image
    #[arg(long, help_heading = BATCH)]
    json: bool,

    /// How many images and frames are baked at the same time [default: one per core]
    #[arg(short = 'j', long, value_name = "N", value_parser = parse_count, help_heading = BATCH)]
    threads: Option<u32>,
}

const BATCH: &str = "Options of the batch";

/// What is baked for an image. On the command line they are for every image; in the file of
/// --overrides, for the images of a rule.
#[derive(Args, Clone, Default)]
#[command(next_help_heading = "Options of an image")]
struct ImageArgs {
    /// The shape of the geometry [default: hull]
    #[arg(short, long, value_enum)]
    algorithm: Option<AlgorithmArg>,

    /// The vertices of the convex polygon, 3 or more [default: 8]
    ///
    /// With 3 it is a triangle around the sprite, which can leave its frame even without --no-stay-inside.
    #[arg(long, value_name = "N", value_parser = parse_vertices)]
    vertices: Option<u32>,

    /// Let the convex polygon leave its sprite
    ///
    /// It can then be smaller when it has few vertices, but it shows what is around the sprite,
    /// like the next frame of a flipbook.
    #[arg(long)]
    no_stay_inside: bool,

    /// The number of stacked quads [default: 8]
    #[arg(long, value_name = "N", value_parser = parse_count)]
    quads: Option<u32>,

    /// Where the stacked quads are cut [default: optimal, or grid with --format strips]
    #[arg(long, value_enum)]
    split: Option<SplitArg>,

    /// The sides of the stacked quads: vertical, or leaning to follow the sprite [default:
    /// rectangle]
    #[arg(long, value_enum)]
    quad_shape: Option<QuadShapeArg>,

    /// The rows that the quads of the grid split share between them [default: content]
    #[arg(long, value_enum)]
    grid_rows: Option<GridRowsArg>,

    /// What is measured in a pixel to tell if it is solid [default: alpha]
    ///
    /// See "Solid pixels" below for the pixels that are transparent.
    #[arg(long, value_enum)]
    filter: Option<FilterArg>,

    /// A color that is never solid, for images that use one instead of transparency
    ///
    /// How close to it a pixel has to be is the threshold as well.
    #[arg(long, value_name = "RRGGBB", value_parser = parse_color)]
    transparent_color: Option<[u8; 3]>,

    /// A pixel is solid when what the filter measures, from 0 to 1, is over this [default: 0.01]
    ///
    /// The default leaves out the faintest pixels, an alpha of 1 or 2 out of 255. With 0, every
    /// pixel that is not fully transparent is solid, and nothing that shows is cut.
    #[arg(long, value_name = "0-1", value_parser = parse_threshold)]
    threshold: Option<f64>,

    /// The frames of a flipbook, each baked on its own: 8x8, or `name` to read them from the
    /// name of each image [default: 1x1]
    ///
    /// Columns then rows. With `name` they are read at the end of the name of each image:
    /// explosion_8x8.png is cut in 8x8, and an image without them in its name is a single
    /// sprite.
    #[arg(long, value_name = "COLUMNSxROWS|name", value_parser = parse_slices)]
    slices: Option<SlicesArg>,

    /// Bake a single geometry that covers every frame of the flipbook
    #[arg(long, conflicts_with = "cover_next_frame")]
    accumulate: bool,

    /// Make the geometry of each frame cover the next one too, the first following the last
    ///
    /// For flipbooks that blend between frames, where a tight geometry cuts into the next frame.
    #[arg(long)]
    cover_next_frame: bool,

    /// The pixels left around the solid pixels of every sprite [default: 0]
    ///
    /// A geometry that fits them exactly cuts the soft edge that texture filtering and mipmaps
    /// add: 1 is enough for a sprite drawn at its own size, and one drawn N times smaller needs
    /// N at most. It does not bring back the pixels under the threshold, see --threshold.
    #[arg(long, value_name = "PIXELS")]
    padding: Option<u32>,

    /// What to write for each image [default: json]
    #[arg(short, long, value_enum)]
    format: Option<FormatArg>,

    /// The size of the numbers of a .strips file [default: 8]
    #[arg(long, value_enum)]
    bits: Option<BitsArg>,
}

/// A line of the file of --overrides: the images it is for, then their options.
#[derive(Parser)]
#[command(
    no_binary_name = true,
    disable_help_flag = true,
    disable_version_flag = true
)]
struct OverrideLine {
    pattern: String,

    #[command(flatten)]
    image: ImageArgs,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum AlgorithmArg {
    /// A convex polygon, see --vertices. The best fit for round sprites with few vertices
    Hull,
    /// Quads stacked on top of each other, see --quads, --split and --quad-shape. Follows tall
    /// and concave sprites, like trees
    Quads,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum SplitArg {
    /// Where it gives the smallest total area, for each frame on its own
    Optimal,
    /// At the same height, over the height of the sprite
    Uniform,
    /// At the same height, over the height of the frame: every frame gets the same quads with
    /// different widths, at the cost of more pixels drawn
    Grid,
    /// On the same rows for every frame of the image, as with grid, but picked where the frames
    /// together have the smallest area. The rows are the "cuts" of the file. With --accumulate
    /// and --cover-next-frame they are picked for what each geometry covers
    Shared,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum QuadShapeArg {
    /// The left and right sides are vertical: a quad is as wide as the sprite is at its widest
    /// between its rows
    Rectangle,
    /// The left and right sides lean to follow the sprite: the same four vertices, fewer pixels
    /// drawn. The most is gained with --split grid and shared
    Trapezoid,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum FilterArg {
    /// How opaque it is
    Alpha,
    /// How bright it looks, for sprites on a black background
    Luminance,
    /// The average of its red, green and blue
    Value,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum GridRowsArg {
    /// The rows that have solid pixels in at least one frame of the image, so that no quad is
    /// spent on rows that are always empty
    Content,
    /// The whole height of the frame, whatever is in it
    Frame,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum FormatArg {
    /// The buffers of the geometry of every frame, as text
    Json,
    /// A small binary table of stacked quads that are cut on the same rows in every frame: two
    /// numbers per quad, four for a trapezoid. Implies --algorithm quads, and --split grid
    /// unless it is given --split shared
    Strips,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum BitsArg {
    /// Half the size: edges are rounded outwards to 1/15 of the width of the frame, which draws
    /// more of the empty pixels around the sprite
    #[value(name = "4")]
    Four,
    /// Edges are rounded outwards to 1/255 of the width of the frame
    #[value(name = "8")]
    Eight,
    /// Exact for frames up to 65535 pixels wide, twice the size
    #[value(name = "16")]
    Sixteen,
}

fn parse_vertices(value: &str) -> Result<u32, String> {
    match value.parse::<u32>() {
        Ok(vertices) if vertices >= 3 => Ok(vertices),
        _ => Err("expected a whole number, 3 or more".into()),
    }
}

fn parse_color(value: &str) -> Result<[u8; 3], String> {
    let hex = value.trim_start_matches('#');
    let error = "expected a color as six hexadecimal digits, like ff00ff";

    if hex.len() != 6 || !hex.is_ascii() {
        return Err(error.into());
    }

    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| error.to_string());

    Ok([channel(0)?, channel(2)?, channel(4)?])
}

fn parse_count(value: &str) -> Result<u32, String> {
    match value.parse::<u32>() {
        Ok(count) if count >= 1 => Ok(count),
        _ => Err("expected a whole number, 1 or more".into()),
    }
}

fn parse_threshold(value: &str) -> Result<f64, String> {
    match value.parse::<f64>() {
        Ok(threshold) if (0.0..=1.0).contains(&threshold) => Ok(threshold),
        _ => Err("expected a number from 0 to 1".into()),
    }
}

/// The frames an image is cut in.
#[derive(Clone, Copy, PartialEq)]
enum SlicesArg {
    /// This many columns and rows
    Count(usize, usize),
    /// What the name of the image ends with, see `slices_of_name`
    Name,
}

fn parse_slices(value: &str) -> Result<SlicesArg, String> {
    if value.eq_ignore_ascii_case("name") {
        return Ok(SlicesArg::Name);
    }

    let error = "expected <columns>x<rows>, like 4x4, or `name` to read them from the name of \
                 each image";
    let (columns, rows) = value.split_once(['x', 'X']).ok_or(error)?;

    match (columns.parse(), rows.parse()) {
        (Ok(columns), Ok(rows)) if columns > 0 && rows > 0 => Ok(SlicesArg::Count(columns, rows)),
        _ => Err(error.into()),
    }
}

struct Image {
    data: Vec<u8>,
    width: usize,
    height: usize,
}

/// The pixels of an image with the colors that the canvas of a browser gives for them, which
/// is where the library reads its pixels. A canvas keeps colors multiplied by alpha, each
/// rounded to a byte, and divides them back when it is read. A pixel that is fully transparent
/// has no color left, whatever a program that paints left under it, and a faint one has few
/// colors to choose from: under an alpha of 1, a channel is either 0 or 255.
fn as_in_a_canvas(data: &[u8]) -> Vec<u8> {
    let mut data = data.to_vec();

    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;

        if alpha == 0 {
            *pixel = [0; 4];
        } else if alpha < 255 {
            for channel in &mut pixel[..3] {
                let kept = (*channel as u32 * alpha + 127) / 255;
                *channel = ((kept * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }

    data
}

/// Reads an image as RGBA pixels, with the colors of the file.
fn decode(path: &Path) -> Result<Image, String> {
    let file = std::fs::File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "there is no file or folder at this path".to_string(),
        _ => format!("the file can't be read: {e}"),
    })?;
    let mut decoder = png::Decoder::new(file);
    decoder.set_transformations(png::Transformations::normalize_to_color8());

    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("not a png image: {e}"))?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    let pixels = (info.width * info.height) as usize;

    let data = match info.color_type {
        png::ColorType::Rgba => {
            buffer.truncate(pixels * 4);
            buffer
        }
        png::ColorType::Rgb => buffer[..pixels * 3]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buffer[..pixels * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buffer[..pixels]
            .iter()
            .flat_map(|&g| [g, g, g, 255])
            .collect(),
        png::ColorType::Indexed => return Err("indexed colors were not expanded".into()),
    };

    Ok(Image {
        data,
        width: info.width as usize,
        height: info.height as usize,
    })
}

/// A string as JSON, with what can't be written as it is escaped.
fn json_string(value: &str) -> String {
    let mut json = String::with_capacity(value.len() + 2);
    json.push('"');

    for c in value.chars() {
        match c {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            c if (c as u32) < 0x20 => json.push_str(&format!("\\u{:04x}", c as u32)),
            c => json.push(c),
        }
    }

    json.push('"');
    json
}

fn main() {
    let result = match Cli::parse().command {
        Command::Bake(args) => bake_command(args),
        Command::Inspect { file } => inspect(&file),
        Command::Bench { assets, out } => bench(&assets, out.as_deref()),
        Command::Profile {
            image,
            columns,
            rows,
            threshold,
        } => decode(&image).map(|image| profile(&image, (columns, rows), threshold)),
        Command::Dump { image, out } => decode(&image).and_then(|image| {
            std::fs::write(&out, &image.data).map_err(|e| e.to_string())?;
            println!("{} {}", image.width, image.height);
            Ok(())
        }),
    };

    if let Err(message) = result {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}

/// What to bake for an image.
#[derive(Clone, Copy)]
struct ImageOptions {
    settings: Settings,
    slices: (usize, usize),
    accumulate: bool,
    cover_next_frame: bool,
    /// Write the table of the quads instead of the buffers of the geometries
    strips: bool,
    /// Cut every frame on the same rows, picked for all of them together
    shared: bool,
    /// Cut the grid over the whole frame instead of the rows that have pixels
    grid_over_frame: bool,
    bits: u16,
    /// Nothing was said about the frames of the image, which is baked as a single sprite
    slices_unsaid: bool,
}

/// Refuses the command line the way clap does for the mistakes it finds on its own.
fn refuse(message: &str) -> ! {
    // built, so that the error shows the usage of `diet-sprite bake` and not of `bake` alone
    let mut command = Cli::command();
    command.build();
    command
        .find_subcommand_mut("bake")
        .expect("the bake command")
        .error(ErrorKind::ArgumentConflict, message)
        .exit()
}

/// Refuses a call that is wrong in what it would do, before anything is baked.
fn wrong(message: &str) -> ! {
    eprintln!("error: {message}");
    std::process::exit(2)
}

/// The frames that the name of an image ends with: 8 columns and 4 rows for `smoke_8x4.png`.
fn slices_of_name(image: &Path) -> Option<(usize, usize)> {
    let stem = image.file_stem()?.to_str()?;
    let digits =
        |text: &str| text.len() - text.trim_end_matches(|c: char| c.is_ascii_digit()).len();

    let rows = digits(stem);
    let (before, rows) = stem.split_at(stem.len() - rows);
    let before = before.strip_suffix(['x', 'X'])?;
    let columns = digits(before);
    let (before, columns) = before.split_at(before.len() - columns);

    // a name like `fox2x2` is not cut: the frames come after something that sets them apart
    if before
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric)
    {
        return None;
    }

    match (columns.parse(), rows.parse()) {
        (Ok(columns), Ok(rows)) if columns > 0 && rows > 0 => Some((columns, rows)),
        _ => None,
    }
}

/// Turns the options of an image in what to bake. Options that would be ignored are refused
/// instead, so that a call that doesn't do what it says never goes unnoticed.
fn image_options(args: &ImageArgs, image: &Path) -> Result<ImageOptions, String> {
    let refuse = |message: &str| Err(message.to_string());
    let strips = args.format == Some(FormatArg::Strips);

    if strips && args.algorithm == Some(AlgorithmArg::Hull) {
        return refuse(
            "--format strips only stores stacked quads, it can't be used with --algorithm hull",
        );
    }
    if strips
        && args
            .split
            .is_some_and(|split| split != SplitArg::Grid && split != SplitArg::Shared)
    {
        return refuse(
            "--format strips stores quads that are cut on the same rows in every frame, it can \
             only be used with --split grid or --split shared",
        );
    }
    if !strips && args.bits.is_some() {
        return refuse("--bits is the size of the numbers of --format strips");
    }

    let quads = strips || args.algorithm == Some(AlgorithmArg::Quads);

    if quads && args.vertices.is_some() {
        return refuse(
            "--vertices is for --algorithm hull, the number of stacked quads is --quads",
        );
    }
    if quads && args.no_stay_inside {
        return refuse(
            "--no-stay-inside is for --algorithm hull, stacked quads never leave their sprite",
        );
    }
    if !quads && args.quads.is_some() {
        return refuse(
            "--quads is for --algorithm quads, the size of the convex polygon is --vertices",
        );
    }
    if !quads && args.split.is_some() {
        return refuse("--split is for --algorithm quads");
    }
    if !quads && args.quad_shape.is_some() {
        return refuse(
            "--quad-shape is for --algorithm quads, a convex polygon has no sides to lean",
        );
    }

    let shared = args.split == Some(SplitArg::Shared);

    if args.grid_rows.is_some() && shared {
        return refuse(
            "--grid-rows is for --split grid, the quads of --split shared always stop at the \
             first and last rows that have pixels",
        );
    }
    if args.grid_rows.is_some() && !strips && args.split != Some(SplitArg::Grid) {
        return refuse("--grid-rows is for --split grid and --format strips");
    }

    let algorithm = if quads {
        Algorithm::StackedQuads {
            quads: args.quads.unwrap_or(8) as usize,
            split: match args.split {
                // the cuts of the shared split are made for the image, not by a split of a frame
                Some(SplitArg::Shared) => Split::Optimal,
                _ if strips => Split::Grid { rows: None },
                None | Some(SplitArg::Optimal) => Split::Optimal,
                Some(SplitArg::Uniform) => Split::Uniform,
                Some(SplitArg::Grid) => Split::Grid { rows: None },
            },
        }
    } else {
        Algorithm::ConvexHull {
            vertices: args.vertices.unwrap_or(8) as usize,
        }
    };

    Ok(ImageOptions {
        // what the library gets later keeps its default
        #[allow(clippy::needless_update)]
        settings: Settings {
            threshold: args.threshold.unwrap_or(0.01),
            algorithm,
            stay_inside: !args.no_stay_inside,
            padding: args.padding.unwrap_or(0) as usize,
            filter: match args.filter {
                None | Some(FilterArg::Alpha) => Filter::Alpha,
                Some(FilterArg::Luminance) => Filter::Luminance,
                Some(FilterArg::Value) => Filter::Value,
            },
            transparent_color: args.transparent_color,
            quad_shape: match args.quad_shape {
                None | Some(QuadShapeArg::Rectangle) => QuadShape::Rectangle,
                Some(QuadShapeArg::Trapezoid) => QuadShape::Trapezoid,
            },
            ..Settings::default()
        },
        slices: match args.slices {
            None => (1, 1),
            Some(SlicesArg::Count(columns, rows)) => (columns, rows),
            Some(SlicesArg::Name) => slices_of_name(image).unwrap_or((1, 1)),
        },
        accumulate: args.accumulate,
        cover_next_frame: args.cover_next_frame,
        strips,
        shared,
        grid_over_frame: args.grid_rows == Some(GridRowsArg::Frame),
        bits: match args.bits {
            Some(BitsArg::Four) => 4,
            Some(BitsArg::Sixteen) => 16,
            Some(BitsArg::Eight) | None => 8,
        },
        slices_unsaid: args.slices.is_none(),
    })
}

impl ImageArgs {
    /// Puts the options of a rule over these: the ones it gives replace what was there.
    fn overlay(&mut self, over: &ImageArgs) {
        let strips = over.format == Some(FormatArg::Strips);

        // a rule that picks a shape leaves behind what was said for the other one, which would
        // be refused next to it: the vertices of every image don't stop a rule from stacking quads
        if strips || over.algorithm == Some(AlgorithmArg::Quads) {
            self.vertices = None;
            self.no_stay_inside = false;
        }
        if strips {
            self.algorithm = self.algorithm.filter(|&a| a == AlgorithmArg::Quads);
            self.split = self
                .split
                .filter(|&split| split == SplitArg::Grid || split == SplitArg::Shared);
        }
        if over.algorithm == Some(AlgorithmArg::Hull) {
            self.quads = None;
            self.split = None;
            self.quad_shape = None;
            self.grid_rows = None;
        }
        if over.format == Some(FormatArg::Json) {
            self.bits = None;
            if self.split != Some(SplitArg::Grid) && over.split != Some(SplitArg::Grid) {
                self.grid_rows = None;
            }
        }
        if over.split.is_some_and(|split| split != SplitArg::Grid) {
            self.grid_rows = None;
        }

        // one geometry for every frame, or one per frame that covers the next: the last word wins
        if over.accumulate {
            self.cover_next_frame = false;
        }
        if over.cover_next_frame {
            self.accumulate = false;
        }

        self.algorithm = over.algorithm.or(self.algorithm);
        self.vertices = over.vertices.or(self.vertices);
        self.no_stay_inside |= over.no_stay_inside;
        self.quads = over.quads.or(self.quads);
        self.split = over.split.or(self.split);
        self.quad_shape = over.quad_shape.or(self.quad_shape);
        self.grid_rows = over.grid_rows.or(self.grid_rows);
        self.filter = over.filter.or(self.filter);
        self.transparent_color = over.transparent_color.or(self.transparent_color);
        self.threshold = over.threshold.or(self.threshold);
        self.slices = over.slices.or(self.slices);
        self.accumulate |= over.accumulate;
        self.cover_next_frame |= over.cover_next_frame;
        self.padding = over.padding.or(self.padding);
        self.format = over.format.or(self.format);
        self.bits = over.bits.or(self.bits);
    }
}

/// A line of the file of --overrides.
struct Rule {
    line: usize,
    pattern: String,
    args: ImageArgs,
}

/// The options that some images get instead of the ones of the command line.
struct Overrides {
    file: PathBuf,
    /// Where the file is, which the paths of its patterns start from
    folder: Option<PathBuf>,
    rules: Vec<Rule>,
}

/// Cuts a line in words like a shell does, as far as quotes go.
fn split_words(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote = None;

    for c in line.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            None => {
                word.push(c);
                started = true;
            }
        }
    }

    if quote.is_some() {
        return Err("a quote is not closed".into());
    }
    if started {
        words.push(word);
    }

    Ok(words)
}

/// Whether a path matches a pattern where `*` is any part of a name, `?` a character of one and
/// `**` any folders.
fn matches(pattern: &[char], path: &[char]) -> bool {
    match pattern {
        [] => path.is_empty(),
        ['*', '*', '/', rest @ ..] => (0..=path.len())
            .filter(|&i| i == 0 || path[i - 1] == '/')
            .any(|i| matches(rest, &path[i..])),
        ['*', '*', rest @ ..] => (0..=path.len()).any(|i| matches(rest, &path[i..])),
        ['*', rest @ ..] => (0..=path.len())
            .take_while(|&i| i == 0 || path[i - 1] != '/')
            .any(|i| matches(rest, &path[i..])),
        ['?', rest @ ..] => path.first().is_some_and(|&c| c != '/') && matches(rest, &path[1..]),
        [c, rest @ ..] => path.first() == Some(c) && matches(rest, &path[1..]),
    }
}

fn read_overrides(file: &Path) -> Result<Overrides, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut rules = Vec::new();

    for (i, line) in text.lines().enumerate() {
        let at = |message: String| format!("{}:{}: {message}", file.display(), i + 1);
        let line = line.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let words = split_words(line).map_err(at)?;

        if words.len() < 2 || words[0].starts_with('-') {
            return Err(at(
                "expected a pattern, then the options of the images it matches, like: \
                 fx/*.png --slices 8x8"
                    .into(),
            ));
        }

        let parsed = OverrideLine::try_parse_from(&words).map_err(|error| {
            // what is wrong, without the tip and the usage that follow it
            let text = error.to_string();
            let text = text.lines().next().unwrap_or_default();
            let text = text.strip_prefix("error: ").unwrap_or(text);

            at(if error.kind() == ErrorKind::UnknownArgument {
                format!(
                    "{text}: a rule takes the options listed under \"Options of an image\" in \
                     `diet-sprite bake --help`"
                )
            } else {
                text.to_string()
            })
        })?;

        rules.push(Rule {
            line: i + 1,
            pattern: parsed.pattern.trim_start_matches("./").to_string(),
            args: parsed.image,
        });
    }

    let folder = match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };

    Ok(Overrides {
        file: file.to_path_buf(),
        folder: folder.canonicalize().ok(),
        rules,
    })
}

impl Overrides {
    /// The options of an image: the ones of the command line, then the ones of every rule that
    /// matches it. Comes with the line of the last one, to tell where options that don't go
    /// together come from.
    fn options_of(
        &self,
        image: &Path,
        base: &ImageArgs,
        used: &mut [bool],
    ) -> (ImageArgs, Option<usize>) {
        let chars = |text: &str| text.chars().collect::<Vec<char>>();
        let name = image.file_name().map(|name| chars(&name.to_string_lossy()));
        // the path from the folder of the file, when the image is inside it
        let path = self.folder.as_ref().and_then(|folder| {
            let image = image.canonicalize().ok()?;
            let parts: Vec<String> = image
                .strip_prefix(folder)
                .ok()?
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();

            Some(chars(&parts.join("/")))
        });

        let mut args = base.clone();
        let mut last = None;

        for (rule, used) in self.rules.iter().zip(used) {
            let against = if rule.pattern.contains('/') {
                &path
            } else {
                &name
            };

            if against
                .as_ref()
                .is_some_and(|against| matches(&chars(&rule.pattern), against))
            {
                args.overlay(&rule.args);
                last = Some(rule.line);
                *used = true;
            }
        }

        (args, last)
    }
}

/// An image to bake, and where it goes under the folders of --out and --preview.
struct Found {
    image: PathBuf,
    relative: PathBuf,
}

/// A .png file, that is not a preview written by --preview.
fn is_image(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".png") && !name.ends_with(".preview.png")
}

/// The entries of a folder that are worth a look: folders that start with a dot are left out.
fn entries(folder: &Path) -> Result<Vec<(PathBuf, String, bool)>, String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;

    Ok(entries
        .filter_map(Result::ok)
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            // not followed when it is a link, so that a folder can't lead back to itself
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            (entry.path(), name, is_folder)
        })
        .filter(|(_, name, is_folder)| !(*is_folder && name.starts_with('.')))
        .collect())
}

fn has_images(folder: &Path) -> bool {
    entries(folder).is_ok_and(|entries| {
        entries.iter().any(|(path, name, is_folder)| {
            if *is_folder {
                has_images(path)
            } else {
                is_image(name)
            }
        })
    })
}

/// Adds the images of a folder, and of the ones inside it when asked. Counts the folders that
/// had images and were not searched.
fn search(
    root: &Path,
    folder: &Path,
    recursive: bool,
    found: &mut Vec<Found>,
    skipped: &mut usize,
) -> Result<(), String> {
    for (path, name, is_folder) in entries(folder)? {
        if is_folder && recursive {
            search(root, &path, recursive, found, skipped)?;
        } else if is_folder {
            *skipped += has_images(&path) as usize;
        } else if is_image(&name) {
            found.push(Found {
                relative: path.strip_prefix(root).unwrap_or(&path).to_path_buf(),
                image: path,
            });
        }
    }

    Ok(())
}

/// The images that were given: a folder stands for the ones it contains.
fn find_images(
    inputs: &[PathBuf],
    recursive: bool,
    warnings: &mut Vec<String>,
) -> Result<Vec<Found>, String> {
    let mut found: Vec<Found> = Vec::new();

    for input in inputs {
        if input.is_dir() {
            let (first, mut skipped) = (found.len(), 0);

            search(input, input, recursive, &mut found, &mut skipped)?;
            found[first..].sort_by(|a, b| a.image.cmp(&b.image));

            if skipped > 0 {
                warnings.push(format!(
                    "{skipped} of the folders inside {} {} not baked: --recursive bakes them too",
                    input.display(),
                    if skipped == 1 {
                        "has images that were"
                    } else {
                        "have images that were"
                    }
                ));
            }
        } else {
            // a path that leads nowhere fails as an image, without stopping the others
            found.push(Found {
                relative: input.file_name().map(PathBuf::from).unwrap_or_default(),
                image: input.clone(),
            });
        }
    }

    // an image that is given twice, like a folder and a file inside it, is baked once
    let mut seen = HashSet::new();
    found.retain(|found| {
        seen.insert(
            found
                .image
                .canonicalize()
                .unwrap_or_else(|_| found.image.clone()),
        )
    });

    Ok(found)
}

/// An image, what to bake for it and where to write it.
struct Job {
    image: PathBuf,
    out: PathBuf,
    preview: Option<PathBuf>,
    options: ImageOptions,
}

/// The images that would be written to the same file, if there are any. Names that only differ
/// by their case count as the same: they are on the file systems of macOS and Windows.
fn collisions(jobs: &[Job]) -> Vec<String> {
    let mut taken: HashMap<String, &Path> = HashMap::new();
    let mut collisions = Vec::new();

    for job in jobs {
        for file in std::iter::once(&job.out).chain(&job.preview) {
            if let Some(other) = taken.insert(file.to_string_lossy().to_lowercase(), &job.image) {
                collisions.push(format!(
                    "{} and {} -> {}",
                    other.display(),
                    job.image.display(),
                    file.display()
                ));
            }
        }
    }

    collisions
}

fn bake_command(args: BakeArgs) -> Result<(), String> {
    // the options of the command line are checked on their own first: a call that is wrong is
    // refused even when it has nothing to bake
    if let Err(message) = image_options(&args.image, Path::new("")) {
        refuse(&message);
    }

    let overrides = args
        .overrides
        .as_deref()
        .map(|file| read_overrides(file).unwrap_or_else(|message| wrong(&message)));

    if let Some(threads) = args.threads {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads as usize)
            .build_global()
            .map_err(|e| e.to_string())?;
    }

    let mut warnings = Vec::new();
    let found = find_images(&args.inputs, args.recursive, &mut warnings)?;
    let mut used = vec![
        false;
        overrides
            .as_ref()
            .map_or(0, |overrides| overrides.rules.len())
    ];

    let jobs: Vec<Job> = found
        .into_iter()
        .map(|Found { image, relative }| {
            let (image_args, line) = match &overrides {
                Some(overrides) => overrides.options_of(&image, &args.image, &mut used),
                None => (args.image.clone(), None),
            };
            let options = image_options(&image_args, &image).unwrap_or_else(|message| {
                match (&overrides, line) {
                    (Some(overrides), Some(line)) => wrong(&format!(
                        "{}:{line}: for {}: {message}",
                        overrides.file.display(),
                        image.display()
                    )),
                    _ => refuse(&message),
                }
            });

            let out = match &args.out {
                Some(folder) => folder.join(&relative),
                None => image.clone(),
            }
            .with_extension(if options.strips { "strips" } else { "json" });
            let preview = args
                .preview
                .as_ref()
                .map(|folder| folder.join(&relative).with_extension("preview.png"));

            Job {
                image,
                out,
                preview,
                options,
            }
        })
        .collect();

    let collisions = collisions(&jobs);

    if !collisions.is_empty() {
        wrong(&format!(
            "nothing was baked, because images would be written to the same file:\n  {}\n\
             Images that have the same name in different folders can be baked by giving the \
             folder they share with --recursive, which keeps their folders under --out, or in \
             separate calls.",
            collisions.join("\n  ")
        ));
    }

    if let Some(overrides) = &overrides {
        for (rule, _) in overrides
            .rules
            .iter()
            .zip(&used)
            .filter(|(_, used)| !**used)
        {
            warnings.push(format!(
                "{}:{}: no image matches {}{}",
                overrides.file.display(),
                rule.line,
                rule.pattern,
                if rule.pattern.contains('/') {
                    ", a path from the folder of the file"
                } else {
                    ""
                }
            ));
        }
    }

    let run = Run {
        dry_run: args.dry_run || args.check,
        force: args.force,
    };
    let start = Instant::now();

    // every image is decoded and baked on its own, so they all go at once
    let results: Vec<Result<Summary, String>> =
        jobs.par_iter().map(|job| bake_image(job, &run)).collect();

    let ms = start.elapsed().as_secs_f64() * 1000.0;

    // what the images have to say about how they were baked
    for (job, summary) in jobs.iter().zip(&results) {
        if let Ok(Summary {
            flipbook: Some((columns, rows, why)),
            ..
        }) = summary
        {
            warnings.push(format!(
                "{} was baked as a single sprite, but {}: if it is a flipbook, bake it with \
                 --slices {columns}x{rows}{}",
                job.image.display(),
                if *why == NAMED {
                    format!("its name ends with {columns}x{rows}")
                } else {
                    format!("its solid pixels are in {columns}x{rows} groups apart from each other")
                },
                if *why == NAMED {
                    " or --slices name"
                } else {
                    ""
                }
            ));
        }
    }

    for option in ["--accumulate", "--cover-next-frame"] {
        let idle: Vec<String> = jobs
            .iter()
            .zip(&results)
            .filter(|(_, summary)| summary.as_ref().is_ok_and(|s| s.idle == Some(option)))
            .map(|(job, _)| job.image.display().to_string())
            .collect();

        if let [first, rest @ ..] = &idle[..] {
            warnings.push(format!(
                "{option} did nothing for {first}{}: {} a single frame, the frames of a flipbook \
                 are given with --slices",
                match rest.len() {
                    0 => String::new(),
                    1 => " and another image".to_string(),
                    others => format!(" and {others} other images"),
                },
                if rest.is_empty() {
                    "it has"
                } else {
                    "they have"
                }
            ));
        }
    }

    for warning in &warnings {
        eprintln!("warning: {warning}");
    }

    let nothing = jobs.is_empty().then(|| {
        format!(
            "there is no .png image in {}",
            args.inputs
                .iter()
                .map(|input| input.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    });

    // in the report too, for what reads it to know why it is empty
    warnings.extend(nothing.clone());
    report(&jobs, &results, &warnings, &args, ms);

    let failed = results.iter().filter(|result| result.is_err()).count();

    if let Some(nothing) = nothing {
        return Err(nothing);
    }
    if failed > 0 {
        return Err(format!(
            "{failed} of {} images could not be baked",
            results.len()
        ));
    }

    let stale = results
        .iter()
        .flatten()
        .filter(|summary| summary.status != Status::Unchanged)
        .count();

    if args.check && stale > 0 {
        return Err(format!(
            "{stale} of {} files {} missing or not up to date: the same call without --check \
             writes them",
            results.len(),
            if stale == 1 { "is" } else { "are" }
        ));
    }

    Ok(())
}

/// Tells what happened to every image and in total, as text or as JSON.
fn report(
    jobs: &[Job],
    results: &[Result<Summary, String>],
    warnings: &[String],
    args: &BakeArgs,
    ms: f64,
) {
    let baked: Vec<&Summary> = results.iter().flatten().collect();
    let failed = results.len() - baked.len();
    let count = |status: Status| baked.iter().filter(|s| s.status == status).count();
    let vertices: usize = baked.iter().map(|summary| summary.vertices).sum();

    // every pixel counts the same: a large atlas weighs more than a small sprite
    let pixels: f64 = baked.iter().map(|summary| summary.pixels as f64).sum();
    let saved = if pixels > 0.0 {
        baked
            .iter()
            .map(|summary| summary.area_reduction * summary.pixels as f64)
            .sum::<f64>()
            / pixels
    } else {
        0.0
    };

    if args.json {
        let images: Vec<String> = jobs
            .iter()
            .zip(results)
            .map(|(job, result)| {
                let image = json_string(&job.image.to_string_lossy());
                match result {
                    Ok(summary) => format!(
                        "\n    {{\"image\":{image},\"output\":{},\"geometries\":{},\"vertices\":{},\"areaSaved\":{},\"slices\":[{},{}],\"frameSize\":[{},{}],\"status\":\"{}\",\"algorithm\":\"{}\"{}{}{}}}",
                        json_string(&job.out.to_string_lossy()),
                        summary.geometries,
                        summary.vertices,
                        summary.area_reduction,
                        summary.slices.0,
                        summary.slices.1,
                        summary.frame.0,
                        summary.frame.1,
                        summary.status.name(),
                        algorithm_name(&job.options.settings),
                        match job.options.quads() {
                            Some((split, shape)) => {
                                format!(",\"split\":\"{split}\",\"quadShape\":\"{shape}\"")
                            }
                            None => String::new(),
                        },
                        match summary.strips_version {
                            Some(version) => format!(",\"stripsVersion\":{version}"),
                            None => String::new(),
                        },
                        match &job.preview {
                            Some(preview) => {
                                format!(",\"preview\":{}", json_string(&preview.to_string_lossy()))
                            }
                            None => String::new(),
                        }
                    ),
                    Err(message) => {
                        format!("\n    {{\"image\":{image},\"error\":{}}}", json_string(message))
                    }
                }
            })
            .collect();
        let warnings: Vec<String> = warnings
            .iter()
            .map(|warning| json_string(warning))
            .collect();

        println!(
            "{{\n  \"baked\":{},\n  \"failed\":{failed},\n  \"milliseconds\":{ms:.1},\n  \"dryRun\":{},\n  \"new\":{},\n  \"changed\":{},\n  \"unchanged\":{},\n  \"vertices\":{vertices},\n  \"areaSaved\":{saved},\n  \"warnings\":[{}],\n  \"images\":[{}\n  ]\n}}",
            baked.len(),
            args.dry_run || args.check,
            count(Status::New),
            count(Status::Changed),
            count(Status::Unchanged),
            warnings.join(","),
            images.join(",")
        );

        return;
    }

    // a table, with the numbers on the right of their column
    let mut rows = vec![[
        "image",
        "slices",
        "frame",
        "shape",
        "geometries",
        "vertices",
        "saved",
        "output",
        "",
    ]
    .map(String::from)];

    for (job, summary) in jobs.iter().zip(results) {
        if let Ok(summary) = summary {
            // the folder of --out is the same on every line, and told once under the table.
            // Without it the file is next to its image, whose folder is at the start of the line
            let output = match &args.out {
                Some(folder) => job.out.strip_prefix(folder).unwrap_or(&job.out),
                None => Path::new(job.out.file_name().unwrap_or(job.out.as_os_str())),
            };

            rows.push([
                job.image.display().to_string(),
                format!("{}x{}", summary.slices.0, summary.slices.1),
                format!("{}x{}", summary.frame.0, summary.frame.1),
                match job.options.quads() {
                    None => "hull",
                    Some((_, "trapezoid")) => "trapezoids",
                    Some(_) => "quads",
                }
                .to_string(),
                summary.geometries.to_string(),
                summary.vertices.to_string(),
                format!("{:.1}%", summary.area_reduction * 100.0),
                output.display().to_string(),
                summary.status.name().to_string(),
            ]);
        }
    }

    if rows.len() > 1 {
        let width = |column: usize| {
            rows.iter()
                .map(|row| row[column].chars().count())
                .max()
                .unwrap_or(0)
        };
        let widths: Vec<usize> = (0..rows[0].len()).map(width).collect();

        for row in &rows {
            let cells: Vec<String> = row
                .iter()
                .enumerate()
                .map(|(column, cell)| match column {
                    4..=6 => format!("{cell:>0$}", widths[column]),
                    8 => cell.clone(),
                    _ => format!("{cell:<0$}", widths[column]),
                })
                .collect();

            println!("{}", cells.join("  ").trim_end());
        }
    }

    for (job, result) in jobs.iter().zip(results) {
        if let Err(message) = result {
            eprintln!("{}  failed: {message}", job.image.display());
        }
    }

    if jobs.is_empty() {
        return;
    }

    let mut total = format!(
        "{} of {} images baked in {ms:.1} ms",
        baked.len(),
        results.len()
    );

    if !baked.is_empty() {
        total.push_str(&format!(
            ": {vertices} vertices, {:.1}% of the pixels saved, {} new, {} changed, {} unchanged",
            saved * 100.0,
            count(Status::New),
            count(Status::Changed),
            count(Status::Unchanged)
        ));
    }

    println!("{total}");

    let folder = match (&args.out, baked.is_empty()) {
        (Some(folder), false) => format!(" in {}", folder.display()),
        _ => String::new(),
    };

    if args.check {
        println!("check: nothing was written{folder}");
    } else if args.dry_run {
        println!("dry run: nothing was written{folder}");
    } else {
        if !folder.is_empty() {
            println!("files are{folder}");
        }
        if let (Some(folder), false) = (&args.preview, baked.is_empty()) {
            println!("previews are in {}", folder.display());
        }
    }
}

/// The shape of the geometry, as the .json files and the report name it.
fn algorithm_name(settings: &Settings) -> &'static str {
    match settings.algorithm {
        Algorithm::ConvexHull { .. } => "convex-hull",
        Algorithm::StackedQuads { .. } => "stacked-quads",
    }
}

impl ImageOptions {
    /// How the stacked quads are cut and the shape they have, as the options name them. None
    /// for a convex polygon.
    fn quads(&self) -> Option<(&'static str, &'static str)> {
        let Algorithm::StackedQuads { split, .. } = self.settings.algorithm else {
            return None;
        };

        Some((
            match split {
                _ if self.shared => "shared",
                Split::Optimal => "optimal",
                Split::Uniform => "uniform",
                Split::Grid { .. } => "grid",
            },
            match self.settings.quad_shape {
                QuadShape::Rectangle => "rectangle",
                QuadShape::Trapezoid => "trapezoid",
            },
        ))
    }
}

/// Prints the table of a .strips file of either version as JSON, with the edges as fractions of
/// the width of a frame.
fn inspect(file: &Path) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let strips = Strips::from_bytes(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    let list = |values: &mut dyn Iterator<Item = String>| values.collect::<Vec<_>>().join(",");

    let frames = list(&mut (0..strips.frames as usize).map(|frame| {
        let quads = list(&mut (0..strips.strips as usize).map(|strip| {
            let sides = strips.sides(frame, strip);

            // left and right, on the top row then on the bottom row when the sides lean
            format!(
                "[{}]",
                list(&mut sides[..strips.values as usize].iter().map(f64::to_string))
            )
        }));
        format!("\n    [{quads}]")
    }));

    // written by hand so that a reader that stops early, like `head`, ends the command quietly
    let mut out = std::io::stdout().lock();
    let written = writeln!(
        out,
        "{{\n  \"file\":{},\n  \"version\":{},\n  \"columns\":{},\n  \"rows\":{},\n  \"frameCount\":{},\n  \"strips\":{},\n  \"bits\":{},\n  \"frameHeight\":{},\n  \"top\":{},\n  \"height\":{},\n  \"quadShape\":\"{}\",\n  \"cuts\":[{}],\n  \"areaSaved\":{},\n  \"frames\":[{}\n  ]\n}}",
        json_string(&file.to_string_lossy()),
        strips.version,
        strips.columns,
        strips.rows,
        strips.frames,
        strips.strips,
        strips.bits,
        strips.frame_height,
        strips.top,
        strips.height,
        if strips.values == 4 {
            "trapezoid"
        } else {
            "rectangle"
        },
        list(&mut strips.cuts.iter().map(u16::to_string)),
        1.0 - strips.coverage(),
        frames
    );

    match written {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => Err(error.to_string()),
        _ => Ok(()),
    }
}

/// What a call does with the files, the same for every image.
struct Run {
    dry_run: bool,
    force: bool,
}

/// What happened to the file of an image, or would with --dry-run.
#[derive(Clone, Copy, PartialEq)]
enum Status {
    /// There was no file
    New,
    /// The file had something else in it
    Changed,
    /// The file already had what was baked, and was left untouched
    Unchanged,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Status::New => "new",
            Status::Changed => "changed",
            Status::Unchanged => "unchanged",
        }
    }
}

struct Summary {
    status: Status,
    slices: (usize, usize),
    /// The size of a frame, in pixels
    frame: (usize, usize),
    /// The pixels of the whole image
    pixels: usize,
    geometries: usize,
    vertices: usize,
    /// The average over the geometries
    area_reduction: f64,
    /// The version of the .strips file, when that is what was written
    strips_version: Option<u16>,
    /// The frames that an image baked as a single sprite seems to have, and what tells
    flipbook: Option<(usize, usize, &'static str)>,
    /// The option that had nothing to do, for an image of a single frame
    idle: Option<&'static str>,
}

/// How the files that `bake` writes start: what is in the way and starts otherwise is not ours.
const JSON_START: &[u8] = b"{\n  \"image\":";
const STRIPS_STARTS: [&[u8]; 2] = [b"DSQ1", b"DSQ2"];

/// Writes what was baked for an image, unless it is there already: a file that doesn't change
/// keeps its date, for what is built from it not to be built again.
fn write_output(path: &Path, bytes: &[u8], run: &Run) -> Result<Status, String> {
    let status = match std::fs::read(path) {
        Ok(existing) if existing == bytes => Status::Unchanged,
        Ok(existing) => {
            let ours = existing.is_empty()
                || existing.starts_with(JSON_START)
                || STRIPS_STARTS
                    .iter()
                    .any(|start| existing.starts_with(start));

            if !ours && !run.force {
                return Err(format!(
                    "{} is in the way and was not written by diet-sprite: write somewhere else \
                     with --out, or replace it with --force",
                    path.display()
                ));
            }

            Status::Changed
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Status::New,
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };

    if !run.dry_run && status != Status::Unchanged {
        write_file(path, bytes)?;
    }

    Ok(status)
}

/// Writes a file, making the folders it is in.
fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let error = |e: std::io::Error| format!("{}: {e}", path.display());

    if let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(error)?;
    }

    std::fs::write(path, bytes).map_err(error)
}

/// What tells that an image baked as a single sprite may be a flipbook: its name, or its pixels.
const NAMED: &str = "name";
const LOOKS: &str = "pixels";

/// The frames that a side of an image is cut in, when its solid pixels are in groups with
/// nothing between them and each group is in a frame of its own: 16 groups of columns that each
/// stay in a sixteenth of the width are 16 columns of frames. None when the groups don't tell.
fn frames_along(solid: &[bool]) -> Option<usize> {
    let mut groups: Vec<(usize, usize)> = Vec::new();

    for (i, _) in solid.iter().enumerate().filter(|(_, solid)| **solid) {
        match groups.last_mut() {
            Some(group) if group.1 == i => group.1 = i + 1,
            _ => groups.push((i, i + 1)),
        }
    }

    let count = groups.len();

    if count == 0 || !solid.len().is_multiple_of(count) {
        return None;
    }

    let frame = solid.len() / count;

    groups
        .iter()
        .enumerate()
        .all(|(i, &(from, to))| from >= i * frame && to <= (i + 1) * frame)
        .then_some(count)
}

/// The frames that an image seems to be cut in, when it was baked as a single sprite without
/// being told to: the ones its name ends with, or the ones its pixels are grouped in, see
/// `frames_along`. Only told for 4 frames or more: a sprite in two parts is not a flipbook.
fn looks_like_a_flipbook(
    path: &Path,
    data: &[u8],
    (width, height): (usize, usize),
    settings: &Settings,
) -> Option<(usize, usize, &'static str)> {
    if let Some((columns, rows)) = slices_of_name(path) {
        if columns * rows > 1 && width.is_multiple_of(columns) && height.is_multiple_of(rows) {
            return Some((columns, rows, NAMED));
        }
    }

    let pixels = |x: usize, y: usize, columns: usize, rows: usize| Pixels {
        data,
        stride: width,
        x,
        y,
        width: columns,
        height: rows,
    };
    let extents = scan_row_extents(&pixels(0, 0, width, height), settings);

    // the alpha byte alone tells when nothing else is measured
    let alpha = (settings.filter == Filter::Alpha && settings.transparent_color.is_none())
        .then(|| min_alpha(settings.threshold));
    let is_solid = |x: usize, y: usize| match alpha {
        Some(alpha) => data[(y * width + x) * 4 + 3] as u32 >= alpha,
        None => count_solid(&pixels(x, y, 1, 1), settings) > 0,
    };

    // the rows that have solid pixels are known, the columns are looked for between the first
    // and last solid pixel of every row
    let rows: Vec<bool> = extents.left.iter().map(|&left| left != -1).collect();
    let mut columns = vec![false; width];

    for (y, (&left, &right)) in extents.left.iter().zip(&extents.right).enumerate() {
        let span = left.max(0) as usize..(right + 1).max(0) as usize;

        for (x, column) in span.clone().zip(&mut columns[span]) {
            *column = *column || is_solid(x, y);
        }
    }

    let (columns, rows) = (frames_along(&columns)?, frames_along(&rows)?);

    (columns * rows >= 4).then_some((columns, rows, LOOKS))
}

fn bake_image(job: &Job, run: &Run) -> Result<Summary, String> {
    let options = &job.options;
    let image = decode(&job.image)?;
    let slices = options.slices;

    if !image.width.is_multiple_of(slices.0) || !image.height.is_multiple_of(slices.1) {
        return Err(format!(
            "{}x{} pixels can't be cut in {}x{} frames of whole pixels",
            image.width, image.height, slices.0, slices.1
        ));
    }

    // what tells if a pixel is solid is measured as the library measures it in a browser.
    // The alpha is the same there, only colors are not
    let measures_color =
        options.settings.filter != Filter::Alpha || options.settings.transparent_color.is_some();
    let measured = if measures_color {
        as_in_a_canvas(&image.data)
    } else {
        Vec::new()
    };
    let measured: &[u8] = if measures_color {
        &measured
    } else {
        &image.data
    };

    let width = image.width / slices.0;
    let height = image.height / slices.1;
    let frame = |i: usize| {
        let indices = (i % slices.0, i / slices.0);
        let pixels = Pixels {
            data: measured,
            stride: image.width,
            x: indices.0 * width,
            y: indices.1 * height,
            width,
            height,
        };
        (pixels, indices)
    };
    let frames = slices.0 * slices.1;

    // the frames of a flipbook don't depend on each other either
    let scanned: Vec<RowExtents> = (0..frames)
        .into_par_iter()
        .map(|i| {
            // padded from the start: everything that follows is made from these
            let extents = scan_row_extents(&frame(i).0, &options.settings);
            pad_extents(&extents, width, options.settings.padding)
        })
        .collect();

    // what each geometry has to cover: every frame, a frame and the one after it, or just a frame
    let (indices, extents): (Vec<(usize, usize)>, Vec<RowExtents>) = if options.accumulate {
        let mut all = scanned[0].clone();
        scanned[1..]
            .iter()
            .for_each(|other| merge_extents(&mut all, other));
        (vec![(0, 0)], vec![all])
    } else {
        (0..frames)
            .map(|i| {
                let mut extents = scanned[i].clone();
                if options.cover_next_frame && frames > 1 {
                    merge_extents(&mut extents, &scanned[(i + 1) % frames]);
                }
                (frame(i).1, extents)
            })
            .unzip()
    };

    // the rows that the quads are cut on when they are the same for every frame of the image.
    // For the grid, the rows that have pixels in at least one frame are shared equally, unless
    // the whole frame was asked for. For the shared split, they are picked where the geometries
    // are the smallest together: on what each of them covers, which is more than its frame with
    // --accumulate and --cover-next-frame
    let mut settings = options.settings;
    let shape = settings.quad_shape;
    let mut rows_of_grid = None;
    let mut cuts = None;

    if let Algorithm::StackedQuads { quads, split } = settings.algorithm {
        if options.shared {
            cuts = Some(get_shared_cuts(&extents, width, quads, shape));
        } else if let Split::Grid { .. } = split {
            let rows = match solid_rows(&scanned) {
                Some(rows) if !options.grid_over_frame => rows,
                _ => (0, height),
            };

            settings.algorithm = Algorithm::StackedQuads {
                quads,
                split: Split::Grid { rows: Some(rows) },
            };
            rows_of_grid = Some(rows);
        }
    }

    // a geometry that was made for every frame is drawn over each of them
    let frame_of = |indices: (usize, usize)| (!options.accumulate).then_some(indices);
    let wants_preview = job.preview.is_some() && !run.dry_run;
    let mut outlines: Vec<Outline> = Vec::new();
    let mut strips_version = None;

    let (bytes, geometries, vertices, area_reduction) = if let (
        true,
        Algorithm::StackedQuads { quads, .. },
    ) = (options.strips, settings.algorithm)
    {
        // the first version of the table whenever it can hold the quads: the ones of the grid,
        // with vertical sides
        let strips = match (&cuts, shape) {
            (Some(cuts), _) => Strips::with_cuts(
                &extents,
                width,
                slices.0,
                slices.1,
                options.bits,
                cuts,
                shape,
            ),
            (None, QuadShape::Trapezoid) => Strips::with_cuts(
                &extents,
                width,
                slices.0,
                slices.1,
                options.bits,
                &Strips::grid_cuts(quads, rows_of_grid.unwrap_or((0, height))),
                shape,
            ),
            (None, QuadShape::Rectangle) => Strips::new(
                &extents,
                width,
                slices.0,
                slices.1,
                quads,
                options.bits,
                rows_of_grid.unwrap_or((0, height)),
            ),
        }?;
        let count = strips.strips as usize;

        strips_version = Some(strips.version);

        if wants_preview {
            // the quads as they are read back from the table, rounding included
            outlines.extend((0..extents.len()).map(|i| {
                let mut outline = Outline {
                    frame: frame_of((i % slices.0, i / slices.0)),
                    points: Vec::new(),
                    index: Vec::new(),
                };

                for strip in 0..count {
                    let [left, right, left_below, right_below] =
                        strips.sides(i, strip).map(|side| side * width as f64);

                    if right <= left && right_below <= left_below {
                        continue;
                    }

                    let top = strips.limit(strip) as f64;
                    let bottom = strips.limit(strip + 1) as f64;
                    let n = outline.points.len() as u32;

                    outline.points.extend([
                        (left, top),
                        (right, top),
                        (left_below, bottom),
                        (right_below, bottom),
                    ]);
                    outline.index.extend([n, n + 2, n + 3, n, n + 3, n + 1]);
                }

                outline
            }));
        }

        (
            strips.to_bytes(),
            extents.len(),
            extents.len() * count * 4,
            1.0 - strips.coverage(),
        )
    } else {
        let size = (width as f64, height as f64);
        let geometries: Vec<((usize, usize), Geometry)> = (0..extents.len())
            .into_par_iter()
            .map(|i| {
                let geometry = match &cuts {
                    Some(cuts) => bake_quads(
                        &get_quads_at(&extents[i], width, cuts, shape),
                        size,
                        slices,
                        indices[i],
                    ),
                    None => bake_extents(&extents[i], width, settings, size, slices, indices[i]),
                };

                (indices[i], geometry)
            })
            .collect();

        let list = |values: &mut dyn Iterator<Item = String>| values.collect::<Vec<_>>().join(",");
        let frames_json = list(&mut geometries.iter().map(|(indices, g)| {
            format!(
                "\n    {{\"index\":[{},{}],\"areaReduction\":{},\"positions\":[{}],\"uv\":[{}],\"indices\":[{}]}}",
                indices.0,
                indices.1,
                g.area_reduction,
                list(&mut g.positions.iter().map(f32::to_string)),
                list(&mut g.uv.iter().map(f32::to_string)),
                list(&mut g.index.iter().map(u32::to_string)),
            )
        }));

        // what a reader can rely on for every frame, each only there when it applies: the
        // shape of the quads when their sides lean, and the rows of a frame that they are cut
        // on when they are the same for every frame, in pixels
        let mut about_quads = String::new();

        if options
            .quads()
            .is_some_and(|(_, shape)| shape == "trapezoid")
        {
            about_quads.push_str("\n  \"quadShape\":\"trapezoid\",");
        }
        if let Some((top, bottom)) = rows_of_grid {
            about_quads.push_str(&format!("\n  \"gridRows\":[{top},{bottom}],"));
        }
        if let Some(cuts) = &cuts {
            about_quads.push_str(&format!(
                "\n  \"cuts\":[{}],",
                list(&mut cuts.iter().map(i32::to_string))
            ));
        }

        let json = format!(
            "{{\n  \"image\":{},\n  \"width\":{},\n  \"height\":{},\n  \"slices\":[{},{}],\n  \"accumulated\":{},\n  \"coversNextFrame\":{},\n  \"padding\":{},\n  \"algorithm\":\"{}\",{}\n  \"frames\":[{}\n  ]\n}}\n",
            json_string(&job.image.file_name().unwrap_or_default().to_string_lossy()),
            image.width,
            image.height,
            slices.0,
            slices.1,
            options.accumulate,
            options.cover_next_frame && !options.accumulate && frames > 1,
            options.settings.padding,
            algorithm_name(&settings),
            about_quads,
            frames_json
        );

        if wants_preview {
            // positions go from -0.5 to 0.5 over the frame, with y up
            outlines.extend(geometries.iter().map(|(indices, g)| {
                Outline {
                    frame: frame_of(*indices),
                    points: g
                        .positions
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|p| {
                            (
                                (p[0] as f64 + 0.5) * width as f64,
                                (0.5 - p[1] as f64) * height as f64,
                            )
                        })
                        .collect(),
                    index: g.index.clone(),
                }
            }));
        }

        (
            json.into_bytes(),
            geometries.len(),
            geometries.iter().map(|(_, g)| g.positions.len() / 3).sum(),
            geometries
                .iter()
                .map(|(_, g)| g.area_reduction)
                .sum::<f64>()
                / geometries.len() as f64,
        )
    };

    let status = write_output(&job.out, &bytes, run)?;

    if let (Some(path), true) = (&job.preview, wants_preview) {
        let (pixels, size) = preview(&image, slices, &outlines);
        write_file(path, &encode(&pixels, size)?)?;
    }

    Ok(Summary {
        status,
        slices,
        frame: (width, height),
        pixels: image.width * image.height,
        geometries,
        vertices,
        area_reduction,
        strips_version,
        flipbook: if options.slices_unsaid {
            looks_like_a_flipbook(
                &job.image,
                measured,
                (image.width, image.height),
                &options.settings,
            )
        } else {
            None
        },
        idle: match frames {
            1 if options.accumulate => Some("--accumulate"),
            1 if options.cover_next_frame => Some("--cover-next-frame"),
            _ => None,
        },
    })
}

/// The triangles of a geometry, in pixels from the top left of its frame.
struct Outline {
    /// The column and row of its frame, or none when it is for every frame
    frame: Option<(usize, usize)>,
    points: Vec<(f64, f64)>,
    index: Vec<u32>,
}

/// Small images are enlarged up to about this many pixels, to tell their pixels from the lines.
const PREVIEW_SIZE: usize = 1024;
/// What the geometry is drawn in: a color that sprites rarely have.
const PREVIEW_COLOR: [u32; 3] = [255, 0, 220];

/// Marks the pixels whose center is in a triangle.
fn fill_triangle(mask: &mut [bool], size: (usize, usize), triangle: [(f64, f64); 3]) {
    let [a, b, c] = triangle;
    let range = |low: f64, high: f64, limit: usize| {
        (low.floor().max(0.0) as usize)..(high.ceil().max(0.0) as usize).min(limit)
    };
    let side = |p: (f64, f64), q: (f64, f64), x: f64, y: f64| {
        (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0)
    };

    for y in range(a.1.min(b.1).min(c.1), a.1.max(b.1).max(c.1), size.1) {
        for x in range(a.0.min(b.0).min(c.0), a.0.max(b.0).max(c.0), size.0) {
            let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
            let sides = [side(a, b, px, py), side(b, c, px, py), side(c, a, px, py)];

            // on the same side of the three edges, whichever way the triangle turns
            if sides.iter().all(|&s| s >= 0.0) || sides.iter().all(|&s| s <= 0.0) {
                mask[y * size.0 + x] = true;
            }
        }
    }
}

/// Marks the pixels of a line, as squares of the given thickness.
fn draw_line(
    mask: &mut [bool],
    size: (usize, usize),
    from: (f64, f64),
    to: (f64, f64),
    thickness: usize,
) {
    let steps = (to.0 - from.0)
        .abs()
        .max((to.1 - from.1).abs())
        .ceil()
        .max(1.0);
    // an edge on the right or the bottom of the image is drawn on its last pixels
    let clamp = |value: f64, limit: usize| (value.floor().max(0.0) as usize).min(limit - thickness);

    for step in 0..=steps as usize {
        let t = step as f64 / steps;
        let x = clamp(from.0 + (to.0 - from.0) * t, size.0);
        let y = clamp(from.1 + (to.1 - from.1) * t, size.1);

        for row in y..y + thickness {
            mask[row * size.0 + x..row * size.0 + x + thickness].fill(true);
        }
    }
}

/// A picture of an image with its geometries drawn over it, as RGB pixels and their size: the
/// image on a checkerboard, the frames it is cut in, the triangles filled lightly, their edges
/// inside the geometry faint and the ones around it bright.
fn preview(
    image: &Image,
    slices: (usize, usize),
    outlines: &[Outline],
) -> (Vec<u8>, (usize, usize)) {
    let scale = (PREVIEW_SIZE / image.width.max(image.height).max(1)).max(1);
    let size = (image.width * scale, image.height * scale);
    let frame = (size.0 / slices.0, size.1 / slices.1);
    let thickness = (size.0.max(size.1) / PREVIEW_SIZE).clamp(1, size.0.min(size.1));

    let mut inside = vec![false; size.0 * size.1];
    let mut inner = vec![false; size.0 * size.1];
    let mut outer = vec![false; size.0 * size.1];

    for outline in outlines {
        // an edge that only one triangle has is around the geometry
        let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
        let triangles = outline.index.as_chunks::<3>().0;

        for [a, b, c] in triangles {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                *edges.entry((*from.min(to), *from.max(to))).or_default() += 1;
            }
        }

        let frames: Vec<(usize, usize)> = match outline.frame {
            Some(frame) => vec![frame],
            None => (0..slices.0 * slices.1)
                .map(|i| (i % slices.0, i / slices.0))
                .collect(),
        };

        for (column, row) in frames {
            let point = |i: u32| {
                let (x, y) = outline.points[i as usize];
                (
                    (column * frame.0) as f64 + x * scale as f64,
                    (row * frame.1) as f64 + y * scale as f64,
                )
            };

            for [a, b, c] in triangles {
                fill_triangle(&mut inside, size, [point(*a), point(*b), point(*c)]);
            }
            for (&(from, to), &count) in &edges {
                let mask = if count == 1 { &mut outer } else { &mut inner };
                draw_line(mask, size, point(from), point(to), thickness);
            }
        }
    }

    let mut pixels = Vec::with_capacity(size.0 * size.1 * 3);

    for y in 0..size.1 {
        for x in 0..size.0 {
            let source = ((y / scale) * image.width + x / scale) * 4;
            let alpha = image.data[source + 3] as u32;
            let ground = if (x / 8 + y / 8) % 2 == 0 { 38 } else { 54 };
            let i = y * size.0 + x;

            // between two frames of a flipbook
            let on_grid = (slices.0 > 1 && x >= frame.0 && x % frame.0 < thickness)
                || (slices.1 > 1 && y >= frame.1 && y % frame.1 < thickness);
            // how much of the color of the geometry goes over the pixel, out of 255
            let (color, amount) = if outer[i] {
                (PREVIEW_COLOR, 255)
            } else if inner[i] {
                (PREVIEW_COLOR, 110)
            } else if on_grid {
                ([255, 255, 255], 70)
            } else if inside[i] {
                (PREVIEW_COLOR, 40)
            } else {
                (PREVIEW_COLOR, 0)
            };

            for (channel, color) in color.iter().enumerate() {
                let under =
                    (image.data[source + channel] as u32 * alpha + ground * (255 - alpha)) / 255;
                pixels.push(((color * amount + under * (255 - amount)) / 255) as u8);
            }
        }
    }

    (pixels, size)
}

/// RGB pixels as a .png file.
fn encode(pixels: &[u8], size: (usize, usize)) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, size.0 as u32, size.1 as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    // about half the size for an image with lines over it, in the same time
    encoder.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);

    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(pixels))
        .map_err(|e| format!("the preview could not be made: {e}"))?;

    Ok(bytes)
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times[times.len() / 2]
}

/// The median time of a call in milliseconds, over at least 20 calls and 400ms.
fn time<T>(mut f: impl FnMut() -> T) -> f64 {
    for _ in 0..3 {
        black_box(f());
    }

    let mut times = Vec::new();
    let begin = Instant::now();

    while times.len() < 20 || begin.elapsed().as_millis() < 400 {
        let start = Instant::now();
        black_box(f());
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }

    median(times)
}

/// Bakes every slice of an image, one after the other.
fn bake_all(image: &Image, slices: (usize, usize), settings: Settings) -> Vec<Geometry> {
    let width = image.width / slices.0;
    let height = image.height / slices.1;
    let mut geometries = Vec::with_capacity(slices.0 * slices.1);

    for vi in 0..slices.1 {
        for hi in 0..slices.0 {
            let pixels = Pixels {
                data: &image.data,
                stride: image.width,
                x: hi * width,
                y: vi * height,
                width,
                height,
            };

            geometries.push(bake(&pixels, settings, slices, (hi, vi)));
        }
    }

    geometries
}

fn bench(assets: &Path, out: Option<&Path>) -> Result<(), String> {
    // name, file, slices, alpha threshold
    let sprites = [
        ("cloud 256x256", "cloud.png", (1, 1), 0.01),
        ("smoke 479x438", "smoke.png", (1, 1), 0.1),
        ("explosion 1024x1024", "explosion.png", (1, 1), 0.01),
        ("impostor 2048x2048", "impostor.png", (1, 1), 0.5),
        ("depth 2048x2048", "depth_1.png", (1, 1), 0.5),
        (
            "impostor, 256 frames of 128x128",
            "impostor.png",
            (16, 16),
            0.5,
        ),
        ("depth, 256 frames of 128x128", "depth_1.png", (16, 16), 0.5),
    ];
    let algorithms = [
        ("8 vertices", Algorithm::ConvexHull { vertices: 8 }),
        (
            "8 quads",
            Algorithm::StackedQuads {
                quads: 8,
                split: Split::Optimal,
            },
        ),
    ];

    let mut json = String::from("[\n");
    println!(
        "{:<34} {:<11} {:>10} {:>12}",
        "sprite", "geometry", "bake ms", "decode ms"
    );

    for (name, file, slices, threshold) in sprites {
        let path = assets.join(file);
        let image = decode(&path)?;
        let decode_ms = median(
            (0..5)
                .map(|_| {
                    let start = Instant::now();
                    black_box(decode(&path).ok());
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect(),
        );

        for (label, algorithm) in algorithms {
            let settings = Settings {
                threshold,
                algorithm,
                ..Settings::default()
            };
            let ms = time(|| bake_all(&image, slices, settings));
            let geometries = bake_all(&image, slices, settings);

            println!("{name:<34} {label:<11} {ms:>10.4} {decode_ms:>12.2}");

            let buffers = |get: fn(&Geometry) -> &Vec<f32>| {
                geometries
                    .iter()
                    .map(|g| {
                        format!(
                            "[{}]",
                            get(g)
                                .iter()
                                .map(f32::to_string)
                                .collect::<Vec<_>>()
                                .join(",")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            };

            json.push_str(&format!(
                "{{\"sprite\":\"{name}\",\"geometry\":\"{label}\",\"ms\":{ms},\"decodeMs\":{decode_ms},\"positions\":[{}],\"uv\":[{}]}},\n",
                buffers(|g| &g.positions),
                buffers(|g| &g.uv)
            ));
        }
    }

    if let Some(out) = out {
        json.truncate(json.len() - 2);
        json.push_str("\n]\n");
        std::fs::write(out, json).map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// The time spent in each step, summed over every slice of an image.
fn profile(image: &Image, slices: (usize, usize), threshold: f64) {
    let width = image.width / slices.0;
    let height = image.height / slices.1;
    let frames: Vec<Pixels> = (0..slices.0 * slices.1)
        .map(|i| Pixels {
            data: &image.data,
            stride: image.width,
            x: (i % slices.0) * width,
            y: (i / slices.0) * height,
            width,
            height,
        })
        .collect();
    let alpha = min_alpha(threshold);
    let bounds = Bounds {
        width: width as f64,
        height: height as f64,
    };

    let extents: Vec<_> = frames
        .iter()
        .map(|f| scan_row_extents_alpha(f, alpha))
        .collect();
    let points: Vec<_> = extents.iter().map(extreme_points).collect();
    let hulls: Vec<_> = points.iter().map(|p| make_hull(p)).collect();

    let scan = time(|| {
        frames
            .iter()
            .map(|f| scan_row_extents_alpha(f, alpha))
            .collect::<Vec<_>>()
    });
    println!("scan            {scan:.4} ms");
    let extreme = time(|| extents.iter().map(extreme_points).collect::<Vec<_>>());
    println!("extreme points  {extreme:.4} ms");
    let hull = time(|| points.iter().map(|p| make_hull(p)).collect::<Vec<_>>());
    println!(
        "convex hull     {hull:.4} ms  ({} points in, {} out on average)",
        points.iter().map(Vec::len).sum::<usize>() / points.len(),
        hulls.iter().map(Vec::len).sum::<usize>() / hulls.len()
    );
    let simplify = time(|| {
        hulls
            .iter()
            .map(|h| simplify_convex_hull_within(h, 8, bounds))
            .collect::<Vec<_>>()
    });
    println!("simplify to 8   {simplify:.4} ms");
    let quads = time(|| {
        extents
            .iter()
            .map(|e| get_stacked_bands(e, 8, Split::Optimal))
            .collect::<Vec<_>>()
    });
    println!("8 stacked quads {quads:.4} ms");
}
