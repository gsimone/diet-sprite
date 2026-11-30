//! Runs the command line as a program, on images made for the occasion.

use diet_sprite_bake::Strips;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn diet_sprite(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_diet-sprite"))
        .args(args)
        .output()
        .expect("the command runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A folder of its own for a test, emptied first.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("diet-sprite-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Writes an image from rows of text, where `#` is a solid pixel.
fn write_png(path: &Path, rows: &[&str]) {
    let mut encoder = png::Encoder::new(
        std::fs::File::create(path).unwrap(),
        rows[0].len() as u32,
        rows.len() as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);

    let data: Vec<u8> = rows
        .iter()
        .flat_map(|row| row.bytes())
        .flat_map(|c| {
            if c == b'#' {
                [255, 255, 255, 255]
            } else {
                [0, 0, 0, 0]
            }
        })
        .collect();

    encoder
        .write_header()
        .unwrap()
        .write_image_data(&data)
        .unwrap();
}

/// Two frames side by side: a bar on the left of the first, on the right of the second.
const FLIPBOOK: [&str; 4] = ["#......#", "#......#", "#......#", "#......#"];

#[test]
fn the_help_describes_every_option() {
    let help = text(&diet_sprite(&["bake", "--help"]).stdout);

    for option in [
        "--algorithm",
        "--vertices",
        "--no-stay-inside",
        "--quads",
        "--grid-rows",
        "--padding",
        "--filter",
        "--transparent-color",
        "--split",
        "--quad-shape",
        "--threshold",
        "--slices",
        "--accumulate",
        "--cover-next-frame",
        "--format",
        "--bits",
        "--out",
        "--json",
        "--threads",
        "--recursive",
        "--overrides",
        "--preview",
        "--dry-run",
        "--check",
        "--force",
        "COLUMNSxROWS|name",
        "Examples:",
        "Options per image:",
        "Solid pixels:",
        "Files:",
        "Report:",
        "Exit status:",
    ] {
        assert!(help.contains(option), "{option} is missing from the help");
    }

    // and the values an option can take
    for value in [
        "hull",
        "quads",
        "optimal",
        "uniform",
        "grid",
        "shared",
        "rectangle",
        "trapezoid",
        "content",
        "frame",
        "json",
        "strips",
    ] {
        assert!(
            help.contains(&format!("- {value}:")),
            "{value} is missing from the help"
        );
    }

    assert!(text(&diet_sprite(&["--help"]).stdout).contains("bake"));

    // -h is the same options on a page: a line for each, without the examples and the sections
    let short = text(&diet_sprite(&["bake", "-h"]).stdout);

    assert!(short.lines().count() < 50, "{short}");
    assert!(short.lines().count() * 4 < help.lines().count());
    assert!(!short.contains("Examples:") && !short.contains("Exit status:"));
    assert!(short.contains("`diet-sprite bake --help`"), "{short}");

    for line in help.lines().filter(|line| line.contains("--")) {
        let Some(option) = line.trim_start().strip_prefix("-") else {
            continue;
        };
        // "-a, --algorithm <ALGORITHM>" or "    --vertices <N>": the name of an option
        let Some(name) = option
            .split_whitespace()
            .find(|word| word.starts_with("--"))
            .filter(|_| line.starts_with("  -") || line.starts_with("      --"))
        else {
            continue;
        };

        assert!(
            short.contains(name),
            "{name} is missing from the short help"
        );
    }
    for values in [
        "[possible values: optimal, uniform, grid, shared]",
        "[possible values: rectangle, trapezoid]",
    ] {
        assert!(short.contains(values), "{short}");
    }
}

#[test]
fn bakes_every_frame_of_a_flipbook_and_reports_it() {
    let folder = folder("flipbook");
    let image = folder.join("bars.png");
    write_png(&image, &FLIPBOOK);

    let output = diet_sprite(&[
        "bake",
        image.to_str().unwrap(),
        "--slices",
        "2x1",
        "--threshold",
        "0.5",
        "--algorithm",
        "quads",
        "--quads",
        "1",
        "--json",
    ]);
    let report = text(&output.stdout);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(report.contains("\"baked\":1") && report.contains("\"failed\":0"));
    assert!(report.contains("\"geometries\":2") && report.contains("\"vertices\":8"));

    // written next to the image: a quad on the left quarter, then one on the right quarter
    let baked = std::fs::read_to_string(folder.join("bars.json")).unwrap();

    assert!(baked.contains("\"index\":[0,0],\"areaReduction\":0.75,\"positions\":[-0.5,0.5,0,-0.25,0.5,0,-0.5,-0.5,0,-0.25,-0.5,0]"));
    assert!(baked.contains("\"index\":[1,0],\"areaReduction\":0.75,\"positions\":[0.25,0.5,0,0.5,0.5,0,0.25,-0.5,0,0.5,-0.5,0]"));

    // covering the next frame makes both as wide as the frame
    let output = diet_sprite(&[
        "bake",
        image.to_str().unwrap(),
        "--slices",
        "2x1",
        "--threshold",
        "0.5",
        "--algorithm",
        "quads",
        "--quads",
        "1",
        "--cover-next-frame",
    ]);
    let baked = std::fs::read_to_string(folder.join("bars.json")).unwrap();

    assert!(output.status.success());
    assert!(baked.contains("\"coversNextFrame\":true"));
    assert_eq!(
        baked
            .matches("\"positions\":[-0.5,0.5,0,0.5,0.5,0,-0.5,-0.5,0,0.5,-0.5,0]")
            .count(),
        2
    );

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_strips_file_can_be_read_back() {
    let folder = folder("strips");
    let image = folder.join("bars.png");
    let out = folder.join("baked");
    write_png(&image, &FLIPBOOK);

    let output = diet_sprite(&[
        "bake",
        image.to_str().unwrap(),
        "--slices",
        "2x1",
        "--threshold",
        "0.5",
        "--format",
        "strips",
        "--quads",
        "2",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));

    let file = out.join("bars.strips");
    // a header of 20 bytes, then 2 frames of 2 strips of 2 numbers
    assert_eq!(std::fs::read(&file).unwrap().len(), 20 + 2 * 2 * 2);

    let inspected = text(&diet_sprite(&["inspect", file.to_str().unwrap()]).stdout);

    assert!(inspected.contains("\"columns\":2") && inspected.contains("\"frameCount\":2"));
    assert!(inspected.contains("\"strips\":2") && inspected.contains("\"bits\":8"));
    // the bars take the whole height of their frame, 4 rows
    assert!(inspected.contains("\"frameHeight\":4,"));
    assert!(inspected.contains("\"top\":0,") && inspected.contains("\"height\":4,"));
    // the first frame from the left edge, the second up to the right edge
    assert!(inspected.contains("[[0,0.25098039215686274],[0,0.25098039215686274]]"));
    assert!(inspected.contains("[[0.7490196078431373,1],[0.7490196078431373,1]]"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_grid_only_covers_the_rows_that_a_frame_uses() {
    let folder = folder("grid-rows");
    let image = folder.join("low.png");
    // two frames of 4x8 pixels: nothing in the 4 rows at the top of either
    write_png(
        &image,
        &[
            "........", "........", "........", "........", ".##.....", ".##.....", "......#.",
            "......#.",
        ],
    );

    let bake = |extra: &[&str]| {
        let output = diet_sprite(
            &[
                &[
                    "bake",
                    image.to_str().unwrap(),
                    "--slices",
                    "2x1",
                    "--threshold",
                    "0.5",
                ],
                &["--algorithm", "quads", "--split", "grid", "--quads", "2"],
                extra,
            ]
            .concat(),
        );
        assert!(output.status.success(), "{}", text(&output.stderr));
        std::fs::read_to_string(folder.join("low.json")).unwrap()
    };

    // two quads of 2 rows over the 4 rows that have pixels: the first frame only fills the upper
    // one and the second the lower one, the other having no width
    let baked = bake(&[]);

    assert!(baked.contains("\"gridRows\":[4,8]"), "{baked}");
    assert!(baked.contains("\"index\":[0,0],\"areaReduction\":0.875,\"positions\":[-0.25,-0,0,0.25,-0,0,-0.25,-0.25,0,0.25,-0.25,0,-0.5,-0.25,0,-0.5,-0.25,0,-0.5,-0.5,0,-0.5,-0.5,0]"), "{baked}");
    assert!(baked.contains("\"index\":[1,0],\"areaReduction\":0.9375,\"positions\":[-0.5,-0,0,-0.5,-0,0,-0.5,-0.25,0,-0.5,-0.25,0,0,-0.25,0,0.25,-0.25,0,0,-0.5,0,0.25,-0.5,0]"), "{baked}");

    // over the whole frame, the first of the two quads is spent on the empty rows
    let baked = bake(&["--grid-rows", "frame"]);

    assert!(baked.contains("\"gridRows\":[0,8]"), "{baked}");
    assert!(baked.contains("\"index\":[0,0],\"areaReduction\":0.75,\"positions\":[-0.5,0.5,0,-0.5,0.5,0,-0.5,-0,0,-0.5,-0,0,-0.25,-0,0,0.25,-0,0,-0.25,-0.5,0,0.25,-0.5,0]"), "{baked}");

    // the table says where its strips start and how tall they are together: the lower half,
    // rounded outwards
    let output = diet_sprite(&[
        "bake",
        image.to_str().unwrap(),
        "--slices",
        "2x1",
        "--threshold",
        "0.5",
        "--format",
        "strips",
        "--quads",
        "2",
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));

    let file = folder.join("low.strips");
    let inspected = text(&diet_sprite(&["inspect", file.to_str().unwrap()]).stdout);

    assert!(inspected.contains("\"frameHeight\":8,"), "{inspected}");
    assert!(
        inspected.contains("\"top\":4,") && inspected.contains("\"height\":4,"),
        "{inspected}"
    );

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn padding_leaves_pixels_around_the_sprite() {
    let folder = folder("padding");
    let image = folder.join("dot.png");
    // 2x2 pixels in the middle of 8x8
    write_png(
        &image,
        &[
            "........", "........", "........", "...##...", "...##...", "........", "........",
            "........",
        ],
    );

    let bake = |padding: &str| {
        let output = diet_sprite(&[
            "bake",
            image.to_str().unwrap(),
            "--threshold",
            "0.5",
            "--algorithm",
            "quads",
            "--quads",
            "1",
            "--padding",
            padding,
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        std::fs::read_to_string(folder.join("dot.json")).unwrap()
    };

    assert!(bake("0")
        .contains("\"positions\":[-0.125,0.125,0,0.125,0.125,0,-0.125,-0.125,0,0.125,-0.125,0]"));

    // two more pixels on every side
    let padded = bake("2");

    assert!(padded.contains("\"padding\":2,"), "{padded}");
    assert!(
        padded.contains(
            "\"positions\":[-0.375,0.375,0,0.375,0.375,0,-0.375,-0.375,0,0.375,-0.375,0]"
        ),
        "{padded}"
    );

    // and never out of the image
    assert!(bake("20").contains("\"positions\":[-0.5,0.5,0,0.5,0.5,0,-0.5,-0.5,0,0.5,-0.5,0]"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn bakes_triangles_and_sprites_on_a_colored_background() {
    let folder = folder("filters");
    let image = folder.join("dot.png");
    write_png(
        &image,
        &[
            "........", "........", "........", "...##...", "...##...", "........", "........",
            "........",
        ],
    );
    let bake = |extra: &[&str]| {
        let output = diet_sprite(&[&["bake", image.to_str().unwrap()], extra].concat());
        assert!(output.status.success(), "{}", text(&output.stderr));
        std::fs::read_to_string(folder.join("dot.json")).unwrap()
    };
    let positions = |baked: &str| -> Vec<f64> {
        let list = baked
            .split("\"positions\":[")
            .nth(1)
            .unwrap()
            .split(']')
            .next()
            .unwrap();
        list.split(',')
            .filter(|v| !v.is_empty())
            .map(|v| v.parse().unwrap())
            .collect()
    };

    // three vertices, further than the sprite itself
    let triangle = positions(&bake(&["--vertices", "3", "--threshold", "0.5"]));
    assert_eq!(triangle.len(), 9);
    assert!(triangle.iter().any(|v| v.abs() > 0.125));

    // the pixels of this image are white, on transparent black: by brightness, only they are solid
    let quad = [
        -0.125, 0.125, 0.0, 0.125, 0.125, 0.0, -0.125, -0.125, 0.0, 0.125, -0.125, 0.0,
    ];
    let bright = bake(&[
        "--filter",
        "luminance",
        "--threshold",
        "0.5",
        "--algorithm",
        "quads",
        "--quads",
        "1",
    ]);
    assert_eq!(positions(&bright), quad);

    // with white as the color that is never solid, nothing is left
    let keyed = bake(&[
        "--filter",
        "value",
        "--threshold",
        "0.1",
        "--transparent-color",
        "#ffffff",
        "--algorithm",
        "quads",
    ]);
    assert!(positions(&keyed).is_empty());

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn options_that_would_be_ignored_are_refused() {
    let folder = folder("refused");
    let image = folder.join("bars.png");
    write_png(&image, &FLIPBOOK);
    let image = image.to_str().unwrap();

    for (args, reason) in [
        (
            vec!["--algorithm", "quads", "--vertices", "6"],
            "--vertices is for --algorithm hull",
        ),
        (vec!["--quads", "4"], "--quads is for --algorithm quads"),
        (vec!["--split", "grid"], "--split is for --algorithm quads"),
        (
            vec!["--algorithm", "quads", "--no-stay-inside"],
            "--no-stay-inside is for --algorithm hull",
        ),
        (
            vec!["--format", "strips", "--split", "optimal"],
            "it can only be used with --split grid or --split shared",
        ),
        (
            vec!["--format", "strips", "--split", "uniform"],
            "it can only be used with --split grid or --split shared",
        ),
        (
            vec!["--quad-shape", "trapezoid"],
            "--quad-shape is for --algorithm quads",
        ),
        (
            vec!["--vertices", "6", "--quad-shape", "rectangle"],
            "--quad-shape is for --algorithm quads",
        ),
        (
            vec!["--algorithm", "quads", "--quad-shape", "round"],
            "possible values: rectangle, trapezoid",
        ),
        (
            vec![
                "--algorithm",
                "quads",
                "--split",
                "shared",
                "--grid-rows",
                "frame",
            ],
            "--grid-rows is for --split grid, the quads of --split shared",
        ),
        (
            vec![
                "--format",
                "strips",
                "--split",
                "shared",
                "--grid-rows",
                "content",
            ],
            "--grid-rows is for --split grid, the quads of --split shared",
        ),
        (
            vec!["--split", "shared"],
            "--split is for --algorithm quads",
        ),
        (
            vec!["--format", "strips", "--algorithm", "hull"],
            "only stores stacked quads",
        ),
        (
            vec!["--bits", "16"],
            "--bits is the size of the numbers of --format strips",
        ),
        (
            vec!["--grid-rows", "frame"],
            "--grid-rows is for --split grid and --format strips",
        ),
        (
            vec!["--accumulate", "--cover-next-frame"],
            "cannot be used with",
        ),
        (
            vec!["--vertices", "2"],
            "expected a whole number, 3 or more",
        ),
        (
            vec!["--transparent-color", "pink"],
            "six hexadecimal digits",
        ),
        (
            vec!["--filter", "hue"],
            "possible values: alpha, luminance, value",
        ),
        (vec!["--slices", "16"], "expected <columns>x<rows>"),
        (vec!["--threshold", "2"], "expected a number from 0 to 1"),
        (
            vec!["--algoritm", "quads"],
            "a similar argument exists: '--algorithm'",
        ),
    ] {
        let output = diet_sprite(&[&["bake", image], args.as_slice()].concat());

        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            text(&output.stderr).contains(reason),
            "{args:?}: {}",
            text(&output.stderr)
        );
    }

    // and nothing was baked
    assert!(!folder.join("bars.json").exists());

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_image_that_fails_does_not_stop_the_others() {
    let folder = folder("failures");
    write_png(&folder.join("bars.png"), &FLIPBOOK);
    std::fs::write(folder.join("broken.png"), "not an image").unwrap();

    // the folder stands for its images
    let output = diet_sprite(&["bake", folder.to_str().unwrap(), "--json"]);
    let report = text(&output.stdout);

    assert_eq!(output.status.code(), Some(1));
    assert!(report.contains("\"baked\":1") && report.contains("\"failed\":1"));
    assert!(report.contains("broken.png\",\"error\":\"not a png image"));
    assert!(folder.join("bars.json").exists());

    std::fs::remove_dir_all(folder).unwrap();
}

/// A sprite that fills the left half of its image.
const HALF: [&str; 4] = ["####....", "####....", "####....", "####...."];

/// Writes an image in a folder that may not be there yet.
fn write_png_in(path: &Path, rows: &[&str]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_png(path, rows);
}

/// The pixels of an image that has no transparency, and its width.
fn read_rgb(path: &Path) -> (Vec<[u8; 3]>, usize) {
    let mut reader = png::Decoder::new(std::fs::File::open(path).unwrap())
        .read_info()
        .unwrap();
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).unwrap();

    assert!(info.color_type == png::ColorType::Rgb);

    let pixels = buffer[..info.buffer_size()]
        .chunks(3)
        .map(|p| [p[0], p[1], p[2]])
        .collect();

    (pixels, info.width as usize)
}

#[test]
fn folders_are_searched_when_asked_and_kept_under_out() {
    let folder = folder("recursive");
    let sprites = folder.join("sprites");
    let out = folder.join("baked");

    write_png_in(&sprites.join("a.png"), &HALF);
    write_png_in(&sprites.join("fx/b.png"), &HALF);
    write_png_in(&sprites.join("fx/deep/c.png"), &HALF);
    // what is not an image to bake: a preview, a folder that starts with a dot, another file
    write_png_in(&sprites.join("fx/b.preview.png"), &HALF);
    write_png_in(&sprites.join(".cache/d.png"), &HALF);
    std::fs::write(sprites.join("fx/notes.txt"), "not an image").unwrap();

    let (sprites, out_arg) = (sprites.to_str().unwrap(), out.to_str().unwrap());

    // without --recursive only the images of the folder itself, and a word about the others
    let output = diet_sprite(&["bake", sprites, "--out", out_arg, "--json"]);
    let report = text(&output.stdout);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(report.contains("\"baked\":1"), "{report}");
    assert!(text(&output.stderr).contains("--recursive"));
    assert!(report.contains("\"warnings\":[\"1 of the folders inside"));
    assert!(out.join("a.json").exists() && !out.join("fx").exists());

    let output = diet_sprite(&["bake", sprites, "--recursive", "--out", out_arg, "--json"]);
    let report = text(&output.stdout);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(report.contains("\"baked\":3"), "{report}");
    assert!(report.contains("\"warnings\":[]"), "{report}");
    assert!(out.join("a.json").exists());
    assert!(out.join("fx/b.json").exists());
    assert!(out.join("fx/deep/c.json").exists());
    assert!(!out.join("fx/b.preview.json").exists() && !out.join(".cache").exists());

    // the short option does the same
    let output = diet_sprite(&["bake", sprites, "-r", "--out", out_arg, "--json"]);
    assert!(text(&output.stdout).contains("\"unchanged\":3"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn images_that_would_share_a_file_are_refused() {
    let folder = folder("collisions");
    let out = folder.join("baked");

    write_png_in(&folder.join("sprites/ui/cloud.png"), &HALF);
    write_png_in(&folder.join("sprites/fx/cloud.png"), &HALF);

    let path = |name: &str| folder.join(name).to_str().unwrap().to_string();
    let out_arg = out.to_str().unwrap();

    let output = diet_sprite(&[
        "bake",
        &path("sprites/ui"),
        &path("sprites/fx"),
        "--out",
        out_arg,
    ]);
    let error = text(&output.stderr);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        error.contains("would be written to the same file"),
        "{error}"
    );
    assert!(error.contains("ui/cloud.png") && error.contains("fx/cloud.png"));
    assert!(error.contains("--recursive"));
    // nothing was baked, not even the first of the two
    assert!(!out.exists());

    // names that only differ by their case are the same file on some systems
    write_png_in(&folder.join("other/Cloud.png"), &HALF);
    let output = diet_sprite(&[
        "bake",
        &path("sprites/ui"),
        &path("other"),
        "--out",
        out_arg,
    ]);
    assert_eq!(output.status.code(), Some(2));

    // previews are files too
    let output = diet_sprite(&[
        "bake",
        &path("sprites/ui"),
        &path("sprites/fx"),
        "--preview",
        out_arg,
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(!folder.join("sprites/ui/cloud.json").exists());

    // the folder they share keeps them apart
    let output = diet_sprite(&["bake", &path("sprites"), "-r", "--out", out_arg]);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(out.join("ui/cloud.json").exists() && out.join("fx/cloud.json").exists());

    // and an image that is given twice is baked once
    let output = diet_sprite(&[
        "bake",
        &path("sprites/ui"),
        &path("sprites/ui/cloud.png"),
        "--out",
        out_arg,
        "--json",
    ]);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("\"baked\":1"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_frames_are_read_from_the_name() {
    let folder = folder("names");

    write_png(&folder.join("bars_2x1.png"), &FLIPBOOK);
    write_png(&folder.join("bars-1X2.png"), &FLIPBOOK);
    write_png(&folder.join("bars.png"), &FLIPBOOK);
    // not set apart from the name, and not frames
    write_png(&folder.join("fox2x1.png"), &FLIPBOOK);
    write_png(&folder.join("bars_0x2.png"), &FLIPBOOK);

    let output = diet_sprite(&[
        "bake",
        folder.to_str().unwrap(),
        "--slices",
        "name",
        "--json",
    ]);
    let report = text(&output.stdout);
    let slices_of = |name: &str| {
        let line = report.lines().find(|line| line.contains(name)).unwrap();
        let slices = line.split("\"slices\":").nth(1).unwrap();
        slices[..slices.find(']').unwrap() + 1].to_string()
    };

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(slices_of("bars_2x1.png"), "[2,1]");
    assert_eq!(slices_of("bars-1X2.png"), "[1,2]");
    assert_eq!(slices_of("bars.png"), "[1,1]");
    assert_eq!(slices_of("fox2x1.png"), "[1,1]");
    assert_eq!(slices_of("bars_0x2.png"), "[1,1]");

    // the size of a frame comes with it
    assert!(report.contains("bars_2x1.json\",\"geometries\":2,"));
    assert!(report.contains("\"slices\":[2,1],\"frameSize\":[4,4]"));

    // without it, names are only names
    let output = diet_sprite(&[
        "bake",
        folder.join("bars_2x1.png").to_str().unwrap(),
        "--json",
    ]);
    assert!(text(&output.stdout).contains("\"slices\":[1,1],\"frameSize\":[8,4]"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_file_gives_other_options_to_some_images() {
    let folder = folder("overrides");
    let sprites = folder.join("sprites");
    let out = folder.join("baked");
    let rules = sprites.join("bake.txt");

    write_png_in(&sprites.join("bars_2x1.png"), &FLIPBOOK);
    write_png_in(&sprites.join("plain.png"), &HALF);
    write_png_in(&sprites.join("trees/palm.png"), &HALF);
    write_png_in(&sprites.join("trees/old/oak.png"), &HALF);
    write_png_in(&sprites.join("my fx/smoke.png"), &FLIPBOOK);

    std::fs::write(
        &rules,
        "# the flipbooks, by their name\n\
         *_2x1.png  --slices 2x1\n\
         \n\
         trees/**   --algorithm quads --quads 1 --padding 2\n\
         trees/*.png --padding 1\n\
         'my fx/smoke.png' --slices name --format strips --quads 2\n\
         ./my?fx/*.png --slices 2x1\n\
         nothing/*.png --slices 4x4\n",
    )
    .unwrap();

    let args = |more: &[&str]| -> Output {
        let mut args = vec![
            "bake",
            sprites.to_str().unwrap(),
            "--recursive",
            "--out",
            out.to_str().unwrap(),
            "--overrides",
            rules.to_str().unwrap(),
            "--threshold",
            "0.5",
        ];
        args.extend_from_slice(more);
        diet_sprite(&args)
    };

    // the vertices of the command line are for the images that stay convex polygons
    let output = args(&["--vertices", "4", "--json"]);
    let report = text(&output.stdout);
    let baked = |name: &str| std::fs::read_to_string(out.join(name)).unwrap();

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(report.contains("\"baked\":5"), "{report}");

    // a pattern without a folder is a name, wherever it is
    assert!(baked("bars_2x1.json").contains("\"slices\":[2,1]"));
    assert!(baked("plain.json").contains("\"algorithm\":\"convex-hull\""));
    assert!(baked("plain.json").contains("\"slices\":[1,1]"));

    // ** goes through folders, * doesn't, and the later rule is over the earlier one
    assert!(baked("trees/palm.json").contains("\"algorithm\":\"stacked-quads\""));
    assert!(baked("trees/palm.json").contains("\"padding\":1"));
    assert!(report.contains("palm.json\",\"geometries\":1,\"vertices\":4,"));
    assert!(baked("trees/old/oak.json").contains("\"algorithm\":\"stacked-quads\""));
    assert!(baked("trees/old/oak.json").contains("\"padding\":2"));

    // quotes, a path that starts with ./ and a rule that changes what is written
    assert!(report.contains("smoke.strips\",\"geometries\":2,\"vertices\":16,"));

    // a rule for nothing is said, on the standard error and in the report
    assert!(text(&output.stderr).contains("bake.txt:8: no image matches nothing/*.png"));
    assert!(report.contains(
        "bake.txt:8: no image matches nothing/*.png, a path from the folder of the file\"]"
    ));

    // options that don't go together after a rule are refused with its line, and nothing is baked
    std::fs::remove_dir_all(&out).unwrap();
    std::fs::write(&rules, "# nothing\nplain.png --quads 2\n").unwrap();
    let output = args(&[]);
    let error = text(&output.stderr);

    assert_eq!(output.status.code(), Some(2));
    assert!(error.contains("bake.txt:2: for "), "{error}");
    assert!(
        error.contains("--quads is for --algorithm quads"),
        "{error}"
    );
    assert!(!out.exists());

    // the same rule is fine when every image is made of quads
    let output = args(&["--algorithm", "quads", "--json"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(baked("plain.json").contains("\"algorithm\":\"stacked-quads\""));

    // a line that can't be read is refused too
    std::fs::remove_dir_all(&out).unwrap();
    for (line, reason) in [
        ("*.png --out elsewhere", "unexpected argument '--out'"),
        ("*.png --slices 3", "expected <columns>x<rows>"),
        ("*.png", "expected a pattern, then the options"),
        ("--slices 2x1", "expected a pattern, then the options"),
        ("'*.png --slices 2x1", "a quote is not closed"),
        (
            "*.png --accumulate --cover-next-frame",
            "cannot be used with",
        ),
    ] {
        std::fs::write(&rules, format!("\n{line}\n")).unwrap();
        let output = args(&[]);
        let error = text(&output.stderr);

        assert_eq!(output.status.code(), Some(2), "{line}");
        assert!(error.contains("bake.txt:2: "), "{line}: {error}");
        assert!(error.contains(reason), "{line}: {error}");
        assert!(!out.exists());
    }

    // and so is a file that is not there
    std::fs::remove_file(&rules).unwrap();
    assert_eq!(args(&[]).status.code(), Some(2));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_preview_draws_the_geometry_over_the_image() {
    let folder = folder("preview");
    let sprites = folder.join("sprites");
    let previews = folder.join("previews");

    write_png_in(&sprites.join("fx/half.png"), &HALF);

    let output = diet_sprite(&[
        "bake",
        sprites.to_str().unwrap(),
        "-r",
        "--threshold",
        "0.5",
        "--algorithm",
        "quads",
        "--quads",
        "1",
        "--preview",
        previews.to_str().unwrap(),
        "--json",
    ]);
    let file = previews.join("fx/half.preview.png");

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("half.preview.png\"}"));

    // 8x4 pixels, enlarged 128 times
    let (pixels, width) = read_rgb(&file);
    let at = |x: usize, y: usize| pixels[y * width + x];

    assert_eq!((width, pixels.len() / width), (1024, 512));
    // the sprite is white, with a bit of the color of the geometry over it
    assert_eq!(at(300, 100), [255, 215, 249]);
    // the quad ends where the sprite does: its edges are in full color
    assert_eq!(at(512, 100), [255, 0, 220]);
    assert_eq!(at(0, 400), [255, 0, 220]);
    assert_eq!(at(300, 0), [255, 0, 220]);
    assert_eq!(at(300, 511), [255, 0, 220]);
    // what the geometry leaves out is the checkerboard that stands for transparency
    let [r, g, b] = at(800, 100);
    assert!(r == g && g == b && r < 64, "{:?}", at(800, 100));

    // each frame of a flipbook has its own, and the table of strips is drawn as it is read back
    let flipbook = sprites.join("bars_2x1.png");
    write_png(&flipbook, &FLIPBOOK);

    for format in ["json", "strips"] {
        let output = diet_sprite(&[
            "bake",
            flipbook.to_str().unwrap(),
            "--slices",
            "name",
            "--threshold",
            "0.5",
            "--format",
            format,
            "--algorithm",
            "quads",
            "--quads",
            "1",
            "--preview",
            previews.to_str().unwrap(),
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));

        let (pixels, width) = read_rgb(&previews.join("bars_2x1.preview.png"));
        let at = |x: usize, y: usize| pixels[y * width + x];

        // a bar on the left of the first frame, one on the right of the second
        assert_eq!(at(64, 300), [255, 215, 249], "{format}");
        assert_eq!(at(960, 300), [255, 215, 249], "{format}");
        // nothing between them, but the line between the two frames
        assert!(at(300, 300)[0] < 64 && at(700, 300)[0] < 64, "{format}");
        assert!(at(512, 300)[0] > 64, "{format}");
    }

    // previews written next to the images are not baked with them
    let output = diet_sprite(&[
        "bake",
        sprites.to_str().unwrap(),
        "--preview",
        sprites.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(sprites.join("bars_2x1.preview.png").exists());

    let output = diet_sprite(&["bake", sprites.to_str().unwrap(), "--json"]);
    assert!(text(&output.stdout).contains("\"baked\":1"));

    // nothing is written by a dry run
    std::fs::remove_dir_all(&previews).unwrap();
    let output = diet_sprite(&[
        "bake",
        flipbook.to_str().unwrap(),
        "--preview",
        previews.to_str().unwrap(),
        "--dry-run",
    ]);
    assert!(output.status.success() && !previews.exists());

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn files_that_would_not_change_are_left_alone() {
    let folder = folder("unchanged");
    let image = folder.join("half.png");
    let out = folder.join("baked");
    let file = out.join("half.json");
    write_png(&image, &HALF);

    let bake = |more: &[&str]| -> String {
        let mut args = vec![
            "bake",
            image.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--json",
        ];
        args.extend_from_slice(more);

        let output = diet_sprite(&args);
        assert!(output.status.success(), "{}", text(&output.stderr));
        text(&output.stdout)
    };
    let modified = || std::fs::metadata(&file).unwrap().modified().unwrap();

    // a dry run tells what would happen and writes nothing, not even the folder
    let report = bake(&["--dry-run"]);
    assert!(report.contains("\"dryRun\":true") && report.contains("\"new\":1"));
    assert!(report.contains("\"status\":\"new\""));
    assert!(!out.exists());

    let report = bake(&[]);
    assert!(report.contains("\"dryRun\":false") && report.contains("\"status\":\"new\""));

    let (first, written) = (std::fs::read(&file).unwrap(), modified());
    std::thread::sleep(std::time::Duration::from_millis(50));

    // the same again: the file keeps its date
    let report = bake(&[]);
    assert!(report.contains("\"status\":\"unchanged\"") && report.contains("\"unchanged\":1"));
    assert_eq!(modified(), written);

    // other options would change it
    let report = bake(&["--padding", "1", "-n"]);
    assert!(report.contains("\"status\":\"changed\"") && report.contains("\"changed\":1"));
    assert_eq!(std::fs::read(&file).unwrap(), first);
    assert_eq!(modified(), written);

    // and do
    let report = bake(&["--padding", "1"]);
    assert!(report.contains("\"status\":\"changed\""));
    assert_ne!(std::fs::read(&file).unwrap(), first);
    assert_ne!(modified(), written);

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_file_of_another_tool_is_not_replaced() {
    let folder = folder("in-the-way");
    let image = folder.join("atlas.png");
    let other = folder.join("atlas.json");
    write_png(&image, &HALF);
    write_png(&folder.join("free.png"), &HALF);
    std::fs::write(&other, "{\"frames\":{}}").unwrap();

    let output = diet_sprite(&["bake", folder.to_str().unwrap(), "--json"]);
    let report = text(&output.stdout);

    // the image fails, the others are baked
    assert_eq!(output.status.code(), Some(1));
    assert!(report.contains("\"baked\":1") && report.contains("\"failed\":1"));
    assert!(
        report.contains("was not written by diet-sprite"),
        "{report}"
    );
    assert!(report.contains("--force"));
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "{\"frames\":{}}");
    assert!(folder.join("free.json").exists());

    // a dry run tells the same
    let output = diet_sprite(&["bake", image.to_str().unwrap(), "--dry-run"]);
    assert_eq!(output.status.code(), Some(1));

    // unless it is forced
    let output = diet_sprite(&["bake", image.to_str().unwrap(), "--force", "--json"]);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("\"status\":\"changed\""));
    assert!(std::fs::read_to_string(&other)
        .unwrap()
        .contains("\"image\":\"atlas.png\""));

    // what diet-sprite wrote is replaced without it, a table of strips as well
    for quads in ["1", "2"] {
        let output = diet_sprite(&[
            "bake",
            image.to_str().unwrap(),
            "--format",
            "strips",
            "--quads",
            quads,
            "--json",
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(text(&output.stdout).contains(if quads == "1" {
            "\"status\":\"new\""
        } else {
            "\"status\":\"changed\""
        }));
    }
    let output = diet_sprite(&["bake", image.to_str().unwrap(), "--padding", "1", "--json"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("\"status\":\"changed\""));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_report_has_the_total_of_the_batch() {
    let folder = folder("report");
    // half of its 32 pixels are left out, and none of the 16 of the other
    write_png(&folder.join("half.png"), &HALF);
    write_png(&folder.join("full.png"), &["####", "####", "####", "####"]);

    let args = [
        "bake",
        folder.to_str().unwrap(),
        "--threshold",
        "0.5",
        "--algorithm",
        "quads",
        "--quads",
        "1",
    ];

    let output = diet_sprite(&[args.as_slice(), &["--json"]].concat());
    let report = text(&output.stdout);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(report.contains("\"baked\":2") && report.contains("\"failed\":0"));
    assert!(report.contains("\"vertices\":8,\n"), "{report}");
    // by pixels: 16 of 48
    assert!(
        report.contains("\"areaSaved\":0.3333333333333333,\n"),
        "{report}"
    );
    assert!(report.contains("\"areaSaved\":0.5,\"slices\":[1,1],\"frameSize\":[8,4]"));
    assert!(report.contains("\"areaSaved\":0,\"slices\":[1,1],\"frameSize\":[4,4]"));
    assert!(report.contains("\"warnings\":[]"));

    // the same for people: a line per image under the names of the columns, then the total
    let output = diet_sprite(&args);
    let report = text(&output.stdout);
    let lines: Vec<&str> = report.lines().collect();

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(lines.len(), 4, "{report}");
    for column in [
        "image",
        "slices",
        "frame",
        "geometries",
        "vertices",
        "saved",
        "output",
    ] {
        assert!(lines[0].contains(column), "{report}");
    }
    assert!(lines[1].contains("full.png") && lines[1].contains("0.0%"));
    assert!(lines[2].contains("half.png") && lines[2].contains("50.0%"));
    assert!(lines[2].contains("8x4") && lines[2].ends_with("half.json  unchanged"));
    assert!(lines[3].starts_with("2 of 2 images baked in "), "{report}");
    assert!(lines[3].contains("8 vertices, 33.3% of the pixels saved"));
    assert!(lines[3].ends_with("0 new, 0 changed, 2 unchanged"));

    // a folder without images is an error, that the report tells about
    let empty = folder.join("empty");
    std::fs::create_dir(&empty).unwrap();
    let output = diet_sprite(&["bake", empty.to_str().unwrap(), "--json"]);
    let report = text(&output.stdout);

    assert_eq!(output.status.code(), Some(1));
    assert!(report.contains("\"baked\":0") && report.contains("\"failed\":0"));
    assert!(
        report.contains("\"warnings\":[\"there is no .png image in "),
        "{report}"
    );
    assert!(text(&output.stderr).contains("there is no .png image in "));

    std::fs::remove_dir_all(folder).unwrap();
}

/// Two frames of 8x8 pixels: stairs that get wider by a pixel a row on the left, down to a
/// pixel from the border, then a wide cap of 2 rows over a narrow trunk.
const STAIRS: [&str; 8] = [
    ".......#########",
    "......##########",
    ".....###...##...",
    "....####...##...",
    "...#####...##...",
    "..######...##...",
    ".#######...##...",
    ".#######...##...",
];

/// The arguments of a call, from the parts they are given in.
fn all<'a>(parts: &[&[&'a str]]) -> Vec<&'a str> {
    parts.concat()
}

/// The numbers of every list of a baked file that has this name, a list per frame.
fn lists(baked: &str, name: &str) -> Vec<Vec<f64>> {
    baked
        .split(&format!("\"{name}\":["))
        .skip(1)
        .map(|rest| {
            rest.split(']')
                .next()
                .unwrap()
                .split(',')
                .filter(|v| !v.is_empty())
                .map(|v| v.parse().unwrap())
                .collect()
        })
        .collect()
}

/// The part of its frame that each geometry of a baked file leaves out.
fn reductions(baked: &str) -> Vec<f64> {
    baked
        .split("\"areaReduction\":")
        .skip(1)
        .map(|rest| rest.split(',').next().unwrap().parse().unwrap())
        .collect()
}

#[test]
fn quads_lean_when_asked() {
    let folder = folder("quad-shape");
    let image = folder.join("stairs.png");
    let previews = folder.join("previews");
    write_png(&image, &STAIRS);

    let bake = |extra: &[&str]| {
        let quads: &[&str] = if extra.contains(&"--quads") {
            &[]
        } else {
            &["--quads", "1"]
        };
        let output = diet_sprite(&all(&[
            &["bake", image.to_str().unwrap(), "--slices", "2x1"],
            &["--threshold", "0.5", "--algorithm", "quads"],
            quads,
            extra,
        ]));
        assert!(output.status.success(), "{}", text(&output.stderr));
        (
            std::fs::read_to_string(folder.join("stairs.json")).unwrap(),
            text(&output.stdout),
        )
    };

    // a quad with vertical sides is as wide as its widest row: 7 pixels of the 8 for the
    // stairs, the whole frame under the cap
    let (plain, report) = bake(&[]);

    assert_eq!(reductions(&plain), [0.125, 0.0]);
    assert!(!plain.contains("quadShape"));
    assert!(report.contains("  quads  "), "{report}");
    // and that is what the option says when it is given: the file is the same
    assert_eq!(bake(&["--quad-shape", "rectangle"]).0, plain);

    // a side that leans follows the stairs as far as it can without leaving the frame: from
    // the middle on the top row to the border on the bottom row, past the corner of the row
    // before the last. The other frame has nothing to follow
    let (leaning, report) = bake(&["--quad-shape", "trapezoid", "--json"]);

    assert!(
        leaning.contains("\"algorithm\":\"stacked-quads\",\n  \"quadShape\":\"trapezoid\",\n"),
        "{leaning}"
    );
    assert_eq!(
        lists(&leaning, "positions")[0],
        [0.0, 0.5, 0.0, 0.5, 0.5, 0.0, -0.5, -0.5, 0.0, 0.5, -0.5, 0.0]
    );
    assert_eq!(
        lists(&leaning, "indices")[0],
        [0.0, 2.0, 3.0, 0.0, 3.0, 1.0]
    );
    assert_eq!(reductions(&leaning), [0.25, 0.0]);
    // the report tells the shape, for a program and for people
    assert!(
        report.contains(
            "\"algorithm\":\"stacked-quads\",\"split\":\"optimal\",\"quadShape\":\"trapezoid\"}"
        ),
        "{report}"
    );
    assert!(bake(&["--quad-shape", "trapezoid"])
        .1
        .contains("  trapezoids  "));
    assert!(bake(&["--json"]).1.contains("\"quadShape\":\"rectangle\"}"));

    // with every split, and never over more than the rectangles of the same split
    for split in ["optimal", "uniform", "grid", "shared"] {
        let quads = ["--quads", "3", "--split", split];
        let (straight, _) = bake(&quads);
        let (leaning, _) = bake(&[&quads[..], &["--quad-shape", "trapezoid"]].concat());
        let total = |baked: &str| reductions(baked).iter().sum::<f64>();

        assert!(total(&leaning) > total(&straight) + 0.02, "{split}");
        assert!(leaning.contains("\"quadShape\":\"trapezoid\""), "{split}");
    }

    // the preview draws the sides where they are. 16x8 pixels are enlarged 64 times: the
    // left side of the first frame goes from 256 pixels in at the top to the border at the
    // bottom, and leaves out the corner that the rectangle covers from 64 pixels in
    bake(&[
        "--quad-shape",
        "trapezoid",
        "--preview",
        previews.to_str().unwrap(),
    ]);
    let (pixels, width) = read_rgb(&previews.join("stairs.preview.png"));
    let at = |x: usize, y: usize| pixels[y * width + x];
    let [r, g, b] = at(100, 100);

    assert_eq!((width, pixels.len() / width), (1024, 512));
    assert!(r == g && g == b && r < 64, "{:?}", at(100, 100));
    assert_eq!(at(480, 100), [255, 215, 249]);
    assert_eq!(at(100, 480), [255, 215, 249]);
    // the side itself, halfway down
    assert_eq!(at(128, 256), [255, 0, 220]);

    bake(&["--preview", previews.to_str().unwrap()]);
    let (pixels, width) = read_rgb(&previews.join("stairs.preview.png"));
    let [r, g, b] = pixels[100 * width + 100];

    assert!(r > g && b > g, "{:?}", [r, g, b]);

    // a rule of the file of --overrides gives the shape to its images, and one that makes
    // them convex polygons takes it back
    let rules = folder.join("bake.txt");
    std::fs::write(&rules, "stairs.png --quad-shape trapezoid\n").unwrap();

    let (baked, _) = bake(&["--overrides", rules.to_str().unwrap()]);
    assert_eq!(baked, bake(&["--quad-shape", "trapezoid"]).0);

    std::fs::write(&rules, "stairs.png --algorithm hull\n").unwrap();
    let (baked, _) = bake(&[
        "--quad-shape",
        "trapezoid",
        "--overrides",
        rules.to_str().unwrap(),
    ]);
    assert!(baked.contains("\"algorithm\":\"convex-hull\"") && !baked.contains("quadShape"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_frames_of_an_image_share_their_cuts_when_asked() {
    let folder = folder("shared");
    let image = folder.join("stairs.png");
    write_png(&image, &STAIRS);

    let bake = |extra: &[&str]| {
        let quads: &[&str] = if extra.contains(&"--quads") {
            &[]
        } else {
            &["--quads", "2"]
        };
        let output = diet_sprite(&all(&[
            &["bake", image.to_str().unwrap(), "--slices", "2x1"],
            &["--threshold", "0.5", "--algorithm", "quads"],
            quads,
            extra,
        ]));
        assert!(output.status.success(), "{}", text(&output.stderr));
        (
            std::fs::read_to_string(folder.join("stairs.json")).unwrap(),
            text(&output.stdout),
        )
    };
    // the rows that the quads of a frame start and end on, from the top of the frame
    let rows = |positions: &[f64]| -> Vec<f64> {
        let mut rows: Vec<f64> = positions
            .chunks(3)
            .map(|p| ((0.5 - p[1]) * 8.0).round())
            .collect();
        rows.dedup();
        rows
    };
    let total = |baked: &str| reductions(baked).iter().sum::<f64>();

    // each frame on its own is cut where that leaves it the least: halfway down the stairs,
    // and under the cap
    let (optimal, _) = bake(&[]);
    let frames = lists(&optimal, "positions");

    assert!(!optimal.contains("\"cuts\""));
    assert_ne!(rows(&frames[0]), rows(&frames[1]));
    assert_eq!(rows(&frames[1]), [0.0, 2.0, 8.0]);

    // together they are cut once, where the two of them cover the least: under the cap, which
    // costs the stairs less than a cut halfway costs the trunk
    let (shared, report) = bake(&["--split", "shared", "--json"]);
    let frames = lists(&shared, "positions");

    assert!(
        shared.contains("\"algorithm\":\"stacked-quads\",\n  \"cuts\":[0,2,8],\n  \"frames\""),
        "{shared}"
    );
    assert!(report.contains("\"split\":\"shared\",\"quadShape\":\"rectangle\""));
    for frame in &frames {
        // the same rows and the same number of vertices in every frame
        assert_eq!(rows(frame), [0.0, 2.0, 8.0]);
        assert_eq!(frame.len(), 2 * 4 * 3);
    }
    // 2 rows of 2 pixels then 6 of 7, and 2 rows of 8 then 6 of 2
    assert_eq!(reductions(&shared), [1.0 - 46.0 / 64.0, 1.0 - 28.0 / 64.0]);

    // more than the quads that each frame picks for itself, less than the ones of a grid
    let (grid, _) = bake(&["--split", "grid"]);

    assert!(grid.contains("\"gridRows\":[0,8]") && !grid.contains("\"cuts\""));
    assert!(total(&optimal) > total(&shared) && total(&shared) > total(&grid));

    // more quads than there are rows to cut on: the ones that are left have no height
    let (many, _) = bake(&["--split", "shared", "--quads", "12"]);

    assert!(
        many.contains("\"cuts\":[0,1,2,3,4,5,6,7,8,8,8,8,8],"),
        "{many}"
    );
    assert_eq!(lists(&many, "positions")[0].len(), 12 * 4 * 3);

    // the cuts are picked for what the geometries cover. All the frames at once: the cap
    // over the stairs, 2 rows of 8 pixels then 6 of 7
    let (accumulated, _) = bake(&["--split", "shared", "--accumulate"]);

    assert!(accumulated.contains("\"accumulated\":true"));
    assert!(accumulated.contains("\"cuts\":[0,2,8],"), "{accumulated}");
    assert_eq!(reductions(&accumulated), [1.0 - 58.0 / 64.0]);

    // or a frame and the next: here both pairs are the two frames, and so the same quads
    let (covering, _) = bake(&["--split", "shared", "--cover-next-frame"]);

    assert!(covering.contains("\"coversNextFrame\":true"));
    assert!(covering.contains("\"cuts\":[0,2,8],"), "{covering}");
    assert_eq!(reductions(&covering), [1.0 - 58.0 / 64.0; 2]);

    // a rule of the file of --overrides can ask for them too, over the split of the others
    let rules = folder.join("bake.txt");
    std::fs::write(&rules, "*.png --split shared\n").unwrap();
    let (ruled, _) = bake(&[
        "--split",
        "grid",
        "--grid-rows",
        "frame",
        "--overrides",
        rules.to_str().unwrap(),
    ]);

    assert_eq!(ruled, shared);

    std::fs::remove_dir_all(folder).unwrap();
}

/// Rows of text for a flipbook of frames that are all different, some rows and a frame empty.
fn blobs(columns: usize, rows: usize, width: usize, height: usize) -> Vec<String> {
    let mut seed = 7u32;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below
    };
    let mut image = vec![vec![b'.'; columns * width]; rows * height];

    for frame in 0..columns * rows {
        // the third frame has nothing in it
        if frame == 2 {
            continue;
        }

        let (x, y) = ((frame % columns) * width, (frame / columns) * height);
        let (mut left, mut right) = (random(width / 2), width / 2 + random(width / 2));

        // from a row of its own to another, drifting a pixel at a time
        let first = random(height / 3);
        let last = height - 1 - random(height / 3);

        for row in first..=last {
            left = (left + random(3)).saturating_sub(1).min(right);
            right = (right + random(3)).saturating_sub(1).clamp(left, width - 1);

            if random(6) > 0 {
                image[y + row][x + left..=x + right].fill(b'#');
            }
        }
    }

    image
        .into_iter()
        .map(|row| String::from_utf8(row).unwrap())
        .collect()
}

#[test]
fn a_strips_file_has_the_quads_of_the_json_file() {
    let folder = folder("round-trip");
    let image = folder.join("blobs.png");
    let (columns, rows, width, height) = (4, 2, 23, 19);
    let pixels = blobs(columns, rows, width, height);

    write_png(
        &image,
        &pixels.iter().map(String::as_str).collect::<Vec<_>>(),
    );

    let mut versions = Vec::new();

    for (quads, version) in [
        (vec![], 1),
        (vec!["--split", "grid", "--grid-rows", "frame"], 1),
        (vec!["--quad-shape", "rectangle"], 1),
        (vec!["--quad-shape", "trapezoid"], 2),
        (vec!["--split", "shared"], 2),
        (vec!["--split", "shared", "--quad-shape", "trapezoid"], 2),
    ] {
        for frames in [vec![], vec!["--accumulate"], vec!["--cover-next-frame"]] {
            for bits in ["4", "8", "16"] {
                let about = format!("{quads:?} {frames:?} {bits} bits");
                let bake = |format: &[&str]| {
                    let output = diet_sprite(&all(&[
                        &["bake", image.to_str().unwrap(), "--slices", "4x2"],
                        &["--threshold", "0.5", "--quads", "5", "--padding", "1"],
                        &quads[..],
                        &frames[..],
                        format,
                    ]));
                    assert!(output.status.success(), "{about}: {}", text(&output.stderr));
                    text(&output.stdout)
                };

                // the same call, written as a table and as geometries. The table implies
                // the quads of a grid: said for the other when it is not given another split
                let report = bake(&["--format", "strips", "--bits", bits, "--json"]);
                let split: &[&str] = if quads.contains(&"--split") {
                    &[]
                } else {
                    &["--split", "grid"]
                };
                bake(&[&["--algorithm", "quads"], split].concat());

                let bytes = std::fs::read(folder.join("blobs.strips")).unwrap();
                let baked = std::fs::read_to_string(folder.join("blobs.json")).unwrap();
                let strips = Strips::from_bytes(&bytes).unwrap();
                let positions = lists(&baked, "positions");
                let max = ((1u32 << strips.bits) - 1) as f64;
                let size = strips.bits as usize;

                // the first version for what it can hold, and the second only for the rest
                assert_eq!(strips.version, version, "{about}");
                assert_eq!(&bytes[..4], format!("DSQ{version}").as_bytes(), "{about}");
                assert!(report.contains(&format!("\"stripsVersion\":{version}}}")));
                assert_eq!(strips.bits.to_string(), bits);
                assert_eq!(
                    strips.values,
                    if quads.contains(&"trapezoid") { 4 } else { 2 },
                    "{about}"
                );
                assert_eq!((strips.columns, strips.rows), (4, 2));
                assert_eq!(strips.frames as usize, positions.len(), "{about}");
                assert_eq!(
                    positions.len(),
                    if frames == ["--accumulate"] { 1 } else { 8 }
                );
                assert_eq!((strips.strips, strips.frame_height), (5, height as u16));

                let values = positions.len() * 5 * strips.values as usize * size / 8;

                assert_eq!(
                    bytes.len(),
                    if version == 1 { 20 } else { 20 + 5 * 2 } + values,
                    "{about}"
                );

                // the rows of the cuts are the ones that the other file tells
                if quads.contains(&"shared") {
                    let cuts = &lists(&baked, "cuts")[0];
                    assert_eq!(strips.cuts.len(), 6, "{about}");
                    assert!(strips.cuts.iter().zip(cuts).all(|(a, b)| *a as f64 == *b));
                } else {
                    let grid = &lists(&baked, "gridRows")[0];
                    assert_eq!(strips.top as f64, grid[0], "{about}");
                    assert_eq!((strips.top + strips.height) as f64, grid[1], "{about}");
                }

                for (frame, positions) in positions.iter().enumerate() {
                    // 5 quads of 4 vertices: top left, top right, bottom left, bottom right
                    assert_eq!(positions.len(), 5 * 4 * 3, "{about}");

                    for (strip, quad) in positions.chunks(12).enumerate() {
                        let about = format!("{about}, frame {frame}, strip {strip}");
                        let sides = strips.sides(frame, strip);
                        let (top, bottom) = (strips.limit(strip), strips.limit(strip + 1));

                        // on the same rows
                        for (vertex, row) in [(0, top), (1, top), (2, bottom), (3, bottom)] {
                            let y = 0.5 - row as f64 / height as f64;
                            assert!((quad[vertex * 3 + 1] - y).abs() < 1e-6, "{about}");
                        }

                        // and each side where it is in the geometry, or outside of it by less
                        // than one of the values a number of that size can take
                        for (vertex, outwards) in [(0, -1.0), (1, 1.0), (2, -1.0), (3, 1.0)] {
                            let moved = (sides[vertex] - (quad[vertex * 3] + 0.5)) * outwards;
                            assert!(
                                (-1e-6..1.0 / max + 1e-6).contains(&moved),
                                "{about}: {sides:?} for {quad:?}"
                            );
                        }
                    }
                }

                // what the report says is saved is what the table covers, a bit more than
                // the geometries
                let saved = reductions(&baked).iter().sum::<f64>() / positions.len() as f64;
                let told: f64 = report
                    .split("\"areaSaved\":")
                    .nth(1)
                    .and_then(|rest| rest.split(',').next())
                    .unwrap()
                    .parse()
                    .unwrap();

                assert!(
                    told <= saved + 1e-6 && told > saved - 2.0 / max - 1e-6,
                    "{about}"
                );

                versions.push(version);
            }
        }
    }

    assert!(versions.contains(&1) && versions.contains(&2));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn both_versions_of_a_strips_file_can_be_inspected() {
    let folder = folder("inspect");
    let image = folder.join("stairs.png");
    write_png(&image, &STAIRS);

    let bake = |extra: &[&str]| {
        let output = diet_sprite(&all(&[
            &["bake", image.to_str().unwrap(), "--slices", "2x1"],
            &["--threshold", "0.5", "--format", "strips", "--quads", "2"],
            extra,
        ]));
        assert!(output.status.success(), "{}", text(&output.stderr));

        let file = folder.join("stairs.strips");
        let output = diet_sprite(&["inspect", file.to_str().unwrap()]);
        assert!(output.status.success(), "{}", text(&output.stderr));

        (std::fs::read(&file).unwrap(), text(&output.stdout))
    };

    // the first version: two quads of 4 rows, each as wide as its widest row
    let (bytes, inspected) = bake(&[]);

    assert_eq!(bytes[..4], *b"DSQ1");
    assert_eq!(bytes.len(), 20 + 2 * 2 * 2);
    for field in [
        "\"version\":1,",
        "\"frameCount\":2,",
        "\"strips\":2,",
        "\"top\":0,",
        "\"height\":8,",
        "\"quadShape\":\"rectangle\",",
        "\"cuts\":[0,4,8],",
    ] {
        assert!(inspected.contains(field), "{field}: {inspected}");
    }
    assert!(
        inspected.contains("\n    [[0.4980392156862745,1],[0.12156862745098039,1]],"),
        "{inspected}"
    );

    // the second: the rows that were picked, and then two numbers per quad
    let (bytes, inspected) = bake(&["--split", "shared"]);

    assert_eq!(bytes[..4], *b"DSQ2");
    // the magic and 7 numbers, 3 rows, then 2 frames of 2 quads of 2 numbers
    assert_eq!(bytes.len(), 18 + 3 * 2 + 2 * 2 * 2);
    assert_eq!(bytes[16..24], [2, 0, 0, 0, 2, 0, 8, 0]);
    for field in [
        "\"version\":2,",
        "\"top\":0,",
        "\"height\":8,",
        "\"quadShape\":\"rectangle\",",
        "\"cuts\":[0,2,8],",
    ] {
        assert!(inspected.contains(field), "{field}: {inspected}");
    }
    assert!(
        inspected.contains("\n    [[0.7490196078431373,1],[0.12156862745098039,1]],"),
        "{inspected}"
    );
    assert!(inspected.contains("\n    [[0,1],[0.37254901960784315,0.6274509803921569]]"));

    // or four when the sides lean: left and right on the top row, then on the bottom row
    let (bytes, inspected) = bake(&["--split", "shared", "--quad-shape", "trapezoid"]);

    assert_eq!(bytes.len(), 18 + 3 * 2 + 2 * 2 * 4);
    assert_eq!(bytes[16..18], [4, 0]);
    assert!(inspected.contains("\"quadShape\":\"trapezoid\","));
    // under the first two rows, the stairs from 3 pixels in to the border, rounded outwards
    assert!(
        inspected.contains(",[0.37254901960784315,1,0,1]],\n"),
        "{inspected}"
    );

    // the rows of a grid are written out for sides that lean, which the first version can't hold
    let (bytes, inspected) = bake(&["--quad-shape", "trapezoid"]);

    assert_eq!(bytes[..4], *b"DSQ2");
    assert!(inspected.contains("\"cuts\":[0,4,8],"), "{inspected}");

    // a file that is in the way is ours to replace in both versions, and one is said to be
    // unchanged when it is
    let output = diet_sprite(&[
        "bake",
        image.to_str().unwrap(),
        "--slices",
        "2x1",
        "--threshold",
        "0.5",
        "--format",
        "strips",
        "--quad-shape",
        "trapezoid",
        "--quads",
        "2",
    ]);
    assert!(text(&output.stdout).contains("stairs.strips  unchanged"));

    // and what is not a strips file is said not to be one
    std::fs::write(folder.join("other.strips"), b"DSQ9 and some more bytes").unwrap();
    let output = diet_sprite(&["inspect", folder.join("other.strips").to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("not a strips file"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_strips_file_refuses_more_than_its_numbers_can_hold() {
    let folder = folder("overflow");
    let image = folder.join("dots.png");
    let row = "#".repeat(256);

    // 256x256 frames of a pixel: 65536 of them, one more than 16 bits count
    write_png(&image, &vec![row.as_str(); 256]);

    for extra in [
        &[][..],
        &["--split", "shared"],
        &["--quad-shape", "trapezoid"],
    ] {
        let output = diet_sprite(&all(&[
            &["bake", image.to_str().unwrap(), "--slices", "256x256"],
            &["--format", "strips", "--json"],
            extra,
        ]));
        let report = text(&output.stdout);

        assert_eq!(output.status.code(), Some(1), "{extra:?}");
        assert!(report.contains("\"baked\":0") && report.contains("\"failed\":1"));
        assert!(
            report.contains("\"error\":\"65536 frames don't fit in a strips file"),
            "{report}"
        );
        assert!(!folder.join("dots.strips").exists());
    }

    // a frame fewer fits, and so do as many frames as geometries of their own
    let output = diet_sprite(&[
        "bake",
        image.to_str().unwrap(),
        "--slices",
        "256x128",
        "--format",
        "strips",
        "--quads",
        "1",
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        std::fs::read(folder.join("dots.strips")).unwrap().len(),
        20 + 32768 * 2
    );

    let output = diet_sprite(&["bake", image.to_str().unwrap(), "--slices", "256x256"]);
    assert!(output.status.success(), "{}", text(&output.stderr));

    // too many quads are refused the same way
    let output = diet_sprite(&[
        "bake",
        image.to_str().unwrap(),
        "--format",
        "strips",
        "--quads",
        "65536",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("65536 strips don't fit in a strips file"));

    std::fs::remove_dir_all(folder).unwrap();
}

/// Writes an image from its RGBA pixels.
fn write_rgba(path: &Path, width: usize, pixels: &[[u8; 4]]) {
    let mut encoder = png::Encoder::new(
        std::fs::File::create(path).unwrap(),
        width as u32,
        (pixels.len() / width) as u32,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&pixels.concat())
        .unwrap();
}

#[test]
fn a_fully_transparent_pixel_has_no_color() {
    let folder = folder("transparent");
    let image = folder.join("leftover.png");

    // 8x8 pixels that a program left white under full transparency, as many do around what
    // was painted, with 2x2 opaque white pixels in the middle
    let mut pixels = vec![[255, 255, 255, 0]; 64];
    for (x, y) in [(3, 3), (4, 3), (3, 4), (4, 4)] {
        pixels[y * 8 + x] = [255, 255, 255, 255];
    }
    write_rgba(&image, 8, &pixels);

    let bake = |extra: &[&str]| {
        let output = diet_sprite(&all(&[
            &["bake", image.to_str().unwrap(), "--threshold", "0.5"],
            &["--algorithm", "quads", "--quads", "1"],
            extra,
        ]));
        assert!(output.status.success(), "{}", text(&output.stderr));
        lists(
            &std::fs::read_to_string(folder.join("leftover.json")).unwrap(),
            "positions",
        )
        .remove(0)
    };
    let middle = [
        -0.125, 0.125, 0.0, 0.125, 0.125, 0.0, -0.125, -0.125, 0.0, 0.125, -0.125, 0.0,
    ];

    // by brightness, the pixels that can't be seen are not solid: as in a browser, where the
    // library reads them as transparent black
    assert_eq!(bake(&["--filter", "alpha"]), middle);
    assert_eq!(bake(&["--filter", "luminance"]), middle);
    assert_eq!(bake(&["--filter", "value"]), middle);

    // and they are not of the color that was left under them either: with black as the color
    // that is never solid they still are not solid, and with white nothing is
    assert_eq!(
        bake(&["--filter", "value", "--transparent-color", "000000"]),
        middle
    );
    assert!(bake(&["--filter", "value", "--transparent-color", "ffffff"]).is_empty());

    // a pixel that is barely there has the color a browser keeps of it: multiplied by an
    // alpha of 1 out of 255 and rounded, a gray of 100 is black. In the file it is bright
    // enough to be solid
    pixels[0] = [100, 100, 100, 1];
    write_rgba(&image, 8, &pixels);

    let threshold = ["--threshold", "0.3", "--algorithm", "quads", "--quads", "1"];
    let bake = |extra: &[&str]| {
        let output = diet_sprite(&all(&[
            &["bake", image.to_str().unwrap()],
            &threshold,
            extra,
        ]));
        assert!(output.status.success(), "{}", text(&output.stderr));
        lists(
            &std::fs::read_to_string(folder.join("leftover.json")).unwrap(),
            "positions",
        )
        .remove(0)
    };

    assert_eq!(bake(&["--filter", "luminance"]), middle);
    assert_eq!(bake(&["--filter", "value"]), middle);

    // and a gray of 200 is white: solid, from the corner of the image to the middle
    pixels[0] = [200, 200, 200, 1];
    write_rgba(&image, 8, &pixels);

    let corner = [
        -0.5, 0.5, 0.0, 0.125, 0.5, 0.0, -0.5, -0.125, 0.0, 0.125, -0.125, 0.0,
    ];

    assert_eq!(bake(&["--filter", "luminance"]), corner);
    assert_eq!(bake(&["--filter", "value"]), corner);

    // half transparent, colors are what they are in the file to a step or two
    pixels[0] = [100, 100, 100, 128];
    write_rgba(&image, 8, &pixels);

    assert_eq!(bake(&["--filter", "luminance"]), corner);

    std::fs::remove_dir_all(folder).unwrap();
}

/// The last word of the line of a report that tells about a file.
fn status(report: &str, file: &str) -> String {
    let line = report
        .lines()
        .find(|line| line.contains(&format!("  {file}  ")))
        .unwrap_or_else(|| panic!("{file} is not in {report}"));

    line.split_whitespace().last().unwrap().to_string()
}

#[test]
fn check_fails_when_a_file_is_missing_or_stale() {
    let folder = folder("check");
    let sprites = folder.join("sprites");
    let out = folder.join("baked");

    write_png_in(&sprites.join("half.png"), &HALF);
    write_png_in(&sprites.join("fx/bars_2x1.png"), &FLIPBOOK);

    let run = |extra: &[&str]| {
        diet_sprite(&all(&[
            &["bake", sprites.to_str().unwrap(), "--recursive"],
            &["--slices", "name", "--threshold", "0.5"],
            &["--out", out.to_str().unwrap()],
            extra,
        ]))
    };

    // nothing was baked yet: every file is missing, and none is written by the check
    let output = run(&["--check"]);
    let report = text(&output.stdout);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(status(&report, "half.json"), "new");
    assert_eq!(status(&report, "fx/bars_2x1.json"), "new");
    assert!(
        report.contains("check: nothing was written in "),
        "{report}"
    );
    assert!(
        text(&output.stderr).contains("2 of 2 files are missing or not up to date"),
        "{}",
        text(&output.stderr)
    );
    assert!(!out.exists());

    // once they are, the same call passes
    assert!(run(&[]).status.success());

    let output = run(&["--check"]);

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("0 new, 0 changed, 2 unchanged"));
    assert!(text(&output.stderr).is_empty());

    // other options, an image that changed or a file that went away are told apart, for a
    // program too
    let before = std::fs::read(out.join("half.json")).unwrap();
    let output = run(&["--check", "--padding", "1", "--json"]);
    let report = text(&output.stdout);

    assert_eq!(output.status.code(), Some(1));
    assert!(report.contains("\"dryRun\":true") && report.contains("\"changed\":2"));
    assert_eq!(std::fs::read(out.join("half.json")).unwrap(), before);

    write_png(&sprites.join("half.png"), &["####", "####", "####", "####"]);
    std::fs::remove_file(out.join("fx/bars_2x1.json")).unwrap();

    let output = run(&["--check"]);
    let report = text(&output.stdout);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(status(&report, "half.json"), "changed");
    assert_eq!(status(&report, "fx/bars_2x1.json"), "new");
    assert!(report.contains("1 new, 1 changed, 0 unchanged"), "{report}");
    assert!(!out.join("fx/bars_2x1.json").exists());
    assert_eq!(std::fs::read(out.join("half.json")).unwrap(), before);

    // a single stale file among the ones that are fine
    assert!(run(&[]).status.success());
    std::fs::remove_file(out.join("half.json")).unwrap();

    let output = run(&["--check"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("1 of 2 files is missing or not up to date"));

    // an image that can't be baked fails the check as it fails a bake
    assert!(run(&[]).status.success());
    std::fs::write(sprites.join("broken.png"), "not an image").unwrap();

    let output = run(&["--check"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("1 of 3 images could not be baked"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_flipbook_baked_as_a_single_sprite_gets_a_hint() {
    let folder = folder("hints");
    let named = folder.join("fire_2x2.png");
    let dots = folder.join("dots.png");
    let single = folder.join("half.png");
    let pair = folder.join("pair.png");

    // four groups of pixels, each in a quarter of the image
    let four = [
        "........", ".##..##.", ".##...#.", "........", "........", ".#...##.", ".##..##.",
        "........",
    ];
    write_png(&named, &HALF);
    write_png(&dots, &four);
    write_png(&single, &HALF);
    // two parts are not enough to tell a flipbook from a sprite
    write_png(&pair, &FLIPBOOK);

    let bake = |extra: &[&str]| {
        let output = diet_sprite(&all(&[
            &["bake", folder.to_str().unwrap(), "--threshold", "0.5"],
            extra,
        ]));
        assert!(output.status.success(), "{}", text(&output.stderr));
        (text(&output.stdout), text(&output.stderr))
    };

    let (report, warnings) = bake(&["--json"]);

    // by its name, which --slices name would have read
    assert!(
        warnings.contains(
            "fire_2x2.png was baked as a single sprite, but its name ends with 2x2: if it is a \
             flipbook, bake it with --slices 2x2 or --slices name"
        ),
        "{warnings}"
    );
    // or by its pixels
    assert!(
        warnings.contains(
            "dots.png was baked as a single sprite, but its solid pixels are in 2x2 groups \
             apart from each other: if it is a flipbook, bake it with --slices 2x2"
        ),
        "{warnings}"
    );
    assert_eq!(warnings.matches("warning: ").count(), 2, "{warnings}");
    // in the report of a program too, and nothing else changes: they are single sprites
    assert!(report.contains("dots.png was baked as a single sprite"));
    assert!(report.contains("\"baked\":4") && !report.contains("\"slices\":[2,2]"));
    assert_eq!(report.matches("\"slices\":[1,1]").count(), 4);

    // nothing to say once the frames were given, whatever they are
    for slices in ["1x1", "2x2", "name"] {
        let (_, warnings) = bake(&["--slices", slices]);
        assert!(!warnings.contains("warning"), "{slices}: {warnings}");
    }

    // an image with pixels between its groups, or groups that are not each in a frame
    write_png(
        &dots,
        &[
            "........", ".##..##.", ".##...#.", ".#......", ".#......", ".#...##.", ".##..##.",
            "........",
        ],
    );
    assert_eq!(bake(&[]).1.matches("warning: ").count(), 1);

    write_png(
        &dots,
        &[
            "........", "..###.#.", "..##..#.", "........", "........", "..#...#.", "..###.#.",
            "........",
        ],
    );
    assert_eq!(bake(&[]).1.matches("warning: ").count(), 1);

    // the other filters look at what they measure
    let mut pixels = vec![[0, 0, 0, 255]; 64];
    for (i, c) in four.concat().bytes().enumerate() {
        if c == b'#' {
            pixels[i] = [255, 255, 255, 255];
        }
    }
    write_rgba(&dots, 8, &pixels);

    assert_eq!(bake(&[]).1.matches("warning: ").count(), 1);
    assert!(bake(&["--filter", "luminance"])
        .1
        .contains("dots.png was baked"));

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn options_for_frames_warn_on_an_image_that_has_one() {
    let folder = folder("idle");
    write_png(&folder.join("half.png"), &HALF);
    write_png(&folder.join("full.png"), &["####", "####", "####", "####"]);
    write_png(&folder.join("bars_2x1.png"), &FLIPBOOK);

    let bake = |extra: &[&str]| {
        let output = diet_sprite(&all(&[
            &["bake", folder.to_str().unwrap(), "--threshold", "0.5"],
            extra,
        ]));
        assert!(output.status.success(), "{}", text(&output.stderr));
        (text(&output.stdout), text(&output.stderr))
    };

    // a line for all of them, and not for the flipbook
    let (_, warnings) = bake(&["--slices", "name", "--cover-next-frame"]);

    assert_eq!(warnings.matches("warning: ").count(), 1, "{warnings}");
    assert!(
        warnings.contains("--cover-next-frame did nothing for ")
            && warnings.contains("full.png and another image: they have a single frame"),
        "{warnings}"
    );
    assert!(!warnings.contains("bars_2x1.png"));

    let (report, warnings) = bake(&["--slices", "name", "--accumulate", "--json"]);

    assert!(
        warnings.contains("--accumulate did nothing for "),
        "{warnings}"
    );
    assert!(report.contains("--accumulate did nothing for "), "{report}");

    // one image, and none when every image has frames
    let half = folder.join("half.png");
    let output = diet_sprite(&["bake", half.to_str().unwrap(), "--accumulate"]);

    assert!(output.status.success());
    assert!(
        text(&output.stderr).contains(
            "half.png: it has a single frame, the frames of a flipbook are given with --slices"
        ),
        "{}",
        text(&output.stderr)
    );

    let bars = folder.join("bars_2x1.png");
    let output = diet_sprite(&[
        "bake",
        bars.to_str().unwrap(),
        "--slices",
        "2x1",
        "--accumulate",
    ]);

    assert!(output.status.success() && text(&output.stderr).is_empty());

    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_report_is_short_about_paths_and_plain_about_a_missing_image() {
    let folder = folder("paths");
    let sprites = folder.join("sprites");
    let out = folder.join("some/long/way/to/baked");

    write_png_in(&sprites.join("fx/half.png"), &HALF);

    // under --out, the path from it: the folder is told once, below the lines
    let output = diet_sprite(&[
        "bake",
        sprites.to_str().unwrap(),
        "-r",
        "--out",
        out.to_str().unwrap(),
    ]);
    let report = text(&output.stdout);
    let lines: Vec<&str> = report.lines().collect();

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(
        lines[0].ends_with("shape  geometries  vertices  saved  output"),
        "{report}"
    );
    assert!(lines[1].ends_with("  fx/half.json  new"), "{report}");
    assert!(!lines[1].contains("baked"), "{report}");
    assert_eq!(lines[3], format!("files are in {}", out.display()));

    // a program gets the whole path
    let output = diet_sprite(&[
        "bake",
        sprites.to_str().unwrap(),
        "-r",
        "--out",
        out.to_str().unwrap(),
        "--json",
        "--dry-run",
    ]);
    assert!(text(&output.stdout).contains(&format!(
        "\"output\":\"{}\"",
        out.join("fx/half.json").display()
    )));

    // next to the image, the name of the file: the folder is the one of the image
    let output = diet_sprite(&["bake", sprites.to_str().unwrap(), "-r", "--dry-run"]);
    let report = text(&output.stdout);

    assert!(
        report
            .lines()
            .nth(1)
            .unwrap()
            .ends_with("%  half.json  new"),
        "{report}"
    );
    assert!(
        report.ends_with("dry run: nothing was written\n"),
        "{report}"
    );

    // a path that leads nowhere is said in words, and the other images are baked
    let missing = sprites.join("nope.png");
    let output = diet_sprite(&[
        "bake",
        missing.to_str().unwrap(),
        sprites.join("fx/half.png").to_str().unwrap(),
    ]);
    let errors = text(&output.stderr);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        errors.contains("nope.png  failed: there is no file or folder at this path"),
        "{errors}"
    );
    assert!(!errors.contains("os error"), "{errors}");
    assert!(sprites.join("fx/half.json").exists());

    std::fs::remove_dir_all(folder).unwrap();
}
