# Command line reference

`diet-sprite` bakes the geometry of `.png` images to files, without a browser. It is made for a build step: give it a folder, get one file per image.

- [Install](#install)
- [Quick start](#quick-start)
- [`diet-sprite bake`](#diet-sprite-bake)
- [Options per image: the overrides file](#options-per-image-the-overrides-file)
- [What is written](#what-is-written)
- [Previews](#previews)
- [`diet-sprite inspect`](#diet-sprite-inspect)
- [Recipes](#recipes)
- [The report](#the-report)
- [Exit status](#exit-status)
- [Limits](#limits)

## Install

You need a [Rust toolchain](https://rustup.rs). From the root of the repository:

```bash
cargo install --path rust
```

This builds the `diet-sprite` binary and puts it in Cargo's `bin` folder. To build it without installing it:

```bash
cd rust && cargo build --release
```

The binary is then `rust/target/release/diet-sprite`.

## Quick start

The examples on this page use the images in `app/assets/` and run from the root of the repository, in the order of the page.

```bash
diet-sprite bake app/assets/ --out baked/
```

```
warning: app/assets/depth_1.png was baked as a single sprite, but its solid pixels are in 16x16 groups apart from each other: if it is a flipbook, bake it with --slices 16x16
warning: app/assets/impostor.png was baked as a single sprite, but its solid pixels are in 16x16 groups apart from each other: if it is a flipbook, bake it with --slices 16x16
image                     slices  frame      shape  geometries  vertices  saved  output
app/assets/cloud.png      1x1     256x256    hull            1         8  23.8%  cloud.json      new
app/assets/depth_1.png    1x1     2048x2048  hull            1         8   4.2%  depth_1.json    new
app/assets/explosion.png  1x1     1024x1024  hull            1         8  13.3%  explosion.json  new
app/assets/impostor.png   1x1     2048x2048  hull            1         8   5.5%  impostor.json   new
app/assets/smoke.png      1x1     479x438    hull            1         8  26.3%  smoke.json      new
app/assets/splos.png      1x1     500x500    hull            1         8  14.5%  splos.json      new
6 of 6 images baked in 10.7 ms: 48 vertices, 6.5% of the pixels saved, 6 new, 0 changed, 0 unchanged
files are in baked/
```

Each image is baked as a single sprite here: a convex polygon of 8 vertices. `impostor.png` and `depth_1.png` are flipbooks of 16×16 frames, which is why so little is saved, and what the two warnings say. Tell the tool with `--slices`:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --out baked/
```

```
image                    slices  frame    shape  geometries  vertices  saved  output
app/assets/impostor.png  16x16   128x128  hull          256      2048  82.4%  impostor.json  changed
1 of 1 images baked in 9.6 ms: 2048 vertices, 82.4% of the pixels saved, 0 new, 1 changed, 0 unchanged
files are in baked/
```

To look at what was baked, ask for [previews](#previews):

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --out baked/ --preview previews/
```

## `diet-sprite bake`

```
diet-sprite bake [OPTIONS] <IMAGE|FOLDER>...
```

Bakes the geometry of images into `.json` or `.strips` files.

`<IMAGE|FOLDER>...` is one or more images to bake. A folder stands for the `.png` files it contains, see `--recursive`.

`diet-sprite bake -h` lists the options, one per line. `diet-sprite bake --help` prints what this page says, in short.

The options come in two groups. The **options of an image** say what is baked. On the command line they are for every image, and a line of an [overrides file](#options-per-image-the-overrides-file) gives them to some images only. The **options of the batch** say which images are baked and what happens to the files.

### Options of an image: the shape

| Option | Value | Default | What it does |
| --- | --- | --- | --- |
| `-a`, `--algorithm` | `hull`, `quads` | `hull` | The shape of the geometry. `hull`: a convex polygon, see `--vertices`. The best fit for round sprites with few vertices. `quads`: quads stacked on top of each other, see `--quads`, `--split` and `--quad-shape`. Follows tall and concave sprites, like trees. |
| `--vertices` | `<N>` | `8` | The vertices of the convex polygon, 3 or more. With 3 it is a triangle around the sprite, which can leave its frame even without --no-stay-inside. |
| `--no-stay-inside` | | | Let the convex polygon leave its sprite. It can then be smaller when it has few vertices, but it shows what is around the sprite, like the next frame of a flipbook. |
| `--quads` | `<N>` | `8` | The number of stacked quads. |
| `--split` | `optimal`, `uniform`, `grid`, `shared` | `optimal`, or `grid` with `--format strips` | Where the stacked quads are cut. `optimal`: where it gives the smallest total area, for each frame on its own. `uniform`: at the same height, over the height of the sprite. `grid`: at the same height, over the height of the frame: every frame gets the same quads with different widths, at the cost of more pixels drawn. `shared`: on the same rows for every frame of the image, as with grid, but picked where the frames together have the smallest area. The rows are the "cuts" of the file. With `--accumulate` and `--cover-next-frame` they are picked for what each geometry covers. |
| `--quad-shape` | `rectangle`, `trapezoid` | `rectangle` | The sides of the stacked quads: vertical, or leaning to follow the sprite. `rectangle`: the left and right sides are vertical: a quad is as wide as the sprite is at its widest between its rows. `trapezoid`: the left and right sides lean to follow the sprite: the same four vertices, fewer pixels drawn. The most is gained with `--split grid` and `shared`. |
| `--grid-rows` | `content`, `frame` | `content` | The rows that the quads of the grid split share between them. `content`: the rows that have solid pixels in at least one frame of the image, so that no quad is spent on rows that are always empty. `frame`: the whole height of the frame, whatever is in it. |

The triangle of `--vertices 3` is the smallest one that is found around the sprite. It is not kept inside the image or the frame, with or without `--no-stay-inside`. See [choosing a shape](../README.md#choosing-a-shape) for pictures of the shapes, and the [measurements](measurements.md) for what each of them draws.

### Options of an image: solid pixels

| Option | Value | Default | What it does |
| --- | --- | --- | --- |
| `--filter` | `alpha`, `luminance`, `value` | `alpha` | What is measured in a pixel to tell if it is solid. `alpha`: how opaque it is. `luminance`: how bright it looks, for sprites on a black background. `value`: the average of its red, green and blue. See [colors](#colors-are-read-as-a-browser-reads-them) for the pixels that are transparent. |
| `--transparent-color` | `<RRGGBB>` | | A color that is never solid, for images that use one instead of transparency. How close to it a pixel has to be is the threshold as well. |
| `--threshold` | `<0-1>` | `0.01` | A pixel is solid when what the filter measures, from 0 to 1, is over this. With `--filter alpha` and the default, the pixels with an alpha of 1 or 2 out of 255 are not solid, and the geometry can leave them out. With `--threshold 0`, every pixel that is not fully transparent is solid. |
| `--padding` | `<PIXELS>` | `0` | The pixels left around the solid pixels of every sprite. A geometry that fits them exactly cuts the soft edge that texture filtering and mipmaps add: 1 is enough for a sprite drawn at its own size, more for one that is drawn smaller. At most about as many pixels as the sprite is times smaller, and often fewer. It does not bring back the pixels under the threshold. |

**To cut nothing at all**, bake with `--threshold 0 --padding 1`. With the defaults, `cloud.png` loses 215 pixels with an alpha of 1 or 2: nobody sees them, but a test that compares the geometry with a full quad finds them. With `--threshold 0 --padding 1` it loses none, and 18.6% of the area is saved instead of 23.8%. See [a geometry that cuts nothing](api.md#a-geometry-that-cuts-nothing).

### Options of an image: flipbooks

| Option | Value | Default | What it does |
| --- | --- | --- | --- |
| `--slices` | `<COLUMNSxROWS\|name>` | `1x1` | The frames of a flipbook, each baked on its own: `8x8`, or `name` to read them from the name of each image. Columns then rows. With `name` they are read at the end of the name of each image: `explosion_8x8.png` is cut in 8x8, and an image without them in its name is a single sprite. |
| `--accumulate` | | | Bake a single geometry that covers every frame of the flipbook. |
| `--cover-next-frame` | | | Make the geometry of each frame cover the next one too, the first following the last. For flipbooks that blend between frames, where a tight geometry cuts into the next frame. |

With `--slices name`, the frames are the `<columns>x<rows>` that the name ends with, after something that sets them apart: `smoke_8x4.png`, `smoke-8x4.png` and `8x4.png` are cut in 8 columns and 4 rows, `fox2x2.png` is not cut.

### Options of an image: the file

| Option | Value | Default | What it does |
| --- | --- | --- | --- |
| `-f`, `--format` | `json`, `strips` | `json` | What to write for each image. `json`: the buffers of the geometry of every frame, as text. `strips`: a small binary table of stacked quads that are cut on the same rows in every frame: two numbers per quad, four for a trapezoid. Implies `--algorithm quads`, and `--split grid` unless it is given `--split shared`. |
| `--bits` | `4`, `8`, `16` | `8` | The size of the numbers of a `.strips` file. `4`: half the size, and edges are rounded outwards to 1/15 of the width of the frame, which draws more of the empty pixels around the sprite. `8`: edges are rounded outwards to 1/255 of the width of the frame. `16`: exact for frames up to 65535 pixels wide, twice the size. |

See the [`.json` format](json-format.md) and the [`.strips` format](strips-format.md).

### Options of the batch

| Option | Value | Default | What it does |
| --- | --- | --- | --- |
| `-r`, `--recursive` | | | Bake the images of the folders inside a folder too, however deep. With `--out`, they keep their folders. |
| `--overrides` | `<FILE>` | | A file that gives other options to some of the images. A pattern and its options per line, see [Options per image](#options-per-image-the-overrides-file). |
| `-o`, `--out` | `<FOLDER>` | next to each image | Where to write the files. The folder is created when it does not exist. |
| `--preview` | `<FOLDER>` | | Write a picture of every image with its geometry drawn over it, in this folder. As `<name>.preview.png`, to check a bake without a browser. See [Previews](#previews). |
| `-n`, `--dry-run` | | | Bake without writing anything, and tell what would be written. The report tells which files would be new, changed or unchanged, and which images would fail. |
| `--check` | | | Write nothing, and fail when a file is missing or would change. For CI. The same call without `--check` is the one that brings the files up to date. What would be written is compared with what each file has, byte for byte: a change of the image or of an option that gives the same file passes. The exit status is 1 when a file is new or changed in the report, 0 when they are all unchanged. Previews are not checked. |
| `--force` | | | Replace the files that are in the way and were not written by diet-sprite. Like the `.json` of another tool next to an image. Without it, these images fail. |
| `--json` | | | Print the report as JSON on the standard output, instead of a line per image. See [The report](#the-report). |
| `-j`, `--threads` | `<N>` | one per core | How many images and frames are baked at the same time. |
| `-h`, `--help` | | | Print help (see a summary with '-h'). |

### Options that are refused

An option that would be ignored is refused, with exit status 2, so that a call never does something else than what it says.

| Call | Refused because |
| --- | --- |
| `--vertices` or `--no-stay-inside` with `--algorithm quads` or `--format strips` | They are for the convex polygon. |
| `--quads`, `--split` or `--quad-shape` without `--algorithm quads` or `--format strips` | They are for stacked quads. |
| `--grid-rows` without `--split grid` or `--format strips` | It is for the grid split. |
| `--grid-rows` with `--split shared` | The quads of the shared split always stop at the first and last rows that have solid pixels. |
| `--bits` without `--format strips` | It is the size of the numbers of a `.strips` file. |
| `--format strips` with `--algorithm hull`, or with `--split optimal` or `uniform` | A `.strips` file only stores stacked quads that are cut on the same rows in every frame. |
| `--accumulate` with `--cover-next-frame` | A geometry that covers every frame already covers the next one. |

Values are checked too: `--vertices` under 3, `--quads` or `--threads` under 1, a `--threshold` outside 0 to 1, `--slices` that is neither `<columns>x<rows>` nor `name`, a `--transparent-color` that is not six hexadecimal digits.

### Colors are read as a browser reads them

`--filter alpha` reads the alpha of the file, which is the same everywhere.

`--filter luminance`, `--filter value` and `--transparent-color` read colors, and read them as the canvas of a browser gives them. That is where the [library](api.md) reads its pixels, so both find the same solid pixels.

- A fully transparent pixel has no color: its red, green and blue are 0, whatever a paint program left under it.
- A partly transparent pixel has its colors multiplied by its alpha, rounded, and divided back. Most pixels keep their color. A very faint pixel keeps little of it.
- Fully transparent and fully opaque pixels are exactly as in a browser. For the others, a browser can round a color one step of 255 away from what is read here, as Chrome does for a few of them. A pixel that is that close to the threshold can be solid here and not in a page, or the other way around.

## Options per image: the overrides file

`--overrides <FILE>` names a text file that gives other options to some of the images. Each line is a rule: a pattern, then the options that the images it matches get. They are the [options of an image](#options-of-an-image-the-shape), written as on the command line.

```text
# sprites/bake.txt
*_16x16.png    --slices 16x16
fx/depth.png   --slices 16x16 --format strips --split shared
clouds/**      --algorithm quads --quads 6 --padding 1
```

### Patterns

| Pattern | Matches |
| --- | --- |
| Without a `/`: `cloud.png`, `*_16x16.png` | The name of an image, in any folder. |
| With a `/`: `fx/depth.png`, `clouds/**` | The path of an image from the folder of the overrides file. An image outside that folder is never matched. A `./` at the start is left out. |
| `*` | Any part of a name. It does not cross a `/`. |
| `?` | One character of a name. |
| `**` | Any folders: `clouds/**` is everything under `clouds/`, `**/smoke.png` is `smoke.png` at any depth. |
| `"my cloud.png"` or `'my cloud.png'` | A pattern with spaces goes between quotes. |

Upper and lower case are different letters: `CLOUD.png` does not match `cloud.png`.

A line that starts with `#` is a comment. Empty lines are skipped. A `#` after the options of a rule is not a comment.

### Which options an image gets

1. An image starts from the options of the command line.
2. It then gets the options of every rule that matches it, from the first line to the last. An option that is given again replaces the one before, so later lines win.
3. A rule can turn `--accumulate`, `--cover-next-frame` and `--no-stay-inside` on, not off. `--accumulate` and `--cover-next-frame` replace each other.
4. A rule that picks another shape, with `--algorithm` or `--format`, drops the options that were for the shape before. With `--vertices 6` on the command line, a rule with `--algorithm quads` gives stacked quads, and the vertices are forgotten for that image.

Only the options of an image go in a rule. `--out`, `--preview` and the other options of the batch are refused.

### Mistakes

| In the file | What happens |
| --- | --- |
| A line that cannot be read: an unknown option, a missing value, a quote that is not closed, options without a pattern | Exit status 2, with `file:line` and what is wrong. Nothing is baked. |
| A rule whose options do not go together with the ones the image already has, like `--algorithm hull` for an image that the command line bakes with `--format strips` | Exit status 2, with `file:line` and the image. Nothing is baked. |
| A rule that matches no image | A warning with `file:line`. The images are baked. |

```
error: sprites/bake.txt:4: for sprites/cloud.png: --vertices is for --algorithm hull, the number of stacked quads is --quads
```

There is a full example in the [recipes](#different-options-for-some-images).

## What is written

- **One file per image, named after it.** `cloud.png` gives `cloud.json` or `cloud.strips`.
- **Without `--out`**, each file is written next to its image.
- **With `--out`**, an image that was given by name is written at the root of the folder. The images of a folder that was given keep the path they have inside it: with `--recursive`, `sprites/fx/fire.png` is written to `baked/fx/fire.json`.
- **A folder stands for its `.png` files**, in the order of their names. Without `--recursive`, the folders inside it are not visited, and a warning tells when they have images.
- **Left out of a folder:** the previews that `--preview` wrote (`*.preview.png`), the folders whose name starts with a dot, and the links to folders. A link to an image is baked.
- **An image that is given twice is baked once**, for example a folder and a file inside it.

### Files that do not change are not written again

A file that already has what would be written is left untouched, and keeps its date. Baking again only changes the files of the images or options that changed. The last word of each line of the report says what happened: `new`, `changed` or `unchanged`.

- `--dry-run` tells what would happen and writes nothing.
- `--check` does the same and exits with status 1 when a file is `new` or `changed`. Run it in CI with the options of the real bake.

Nothing is ever deleted. An image that was removed, or that is now baked to the other format, leaves its old file behind.

### Files that are in the way

A file that is where a baked file goes and was not written by diet-sprite is not replaced. The image fails, and the others are still baked:

```
sprites/cloud.png  failed: sprites/cloud.json is in the way and was not written by diet-sprite: write somewhere else with --out, or replace it with --force
```

`--force` replaces it. A file counts as written by diet-sprite when it starts like one of its `.json` or `.strips` files, or when it is empty.

### Two images for the same file

When two images would be written to the same file, nothing is baked and the exit status is 2:

```
error: nothing was baked, because images would be written to the same file:
  a/tree.png and b/tree.png -> out/tree.json
Images that have the same name in different folders can be baked by giving the folder they share with --recursive, which keeps their folders under --out, or in separate calls.
```

Names that only differ by their case count as the same file, as they are on macOS and Windows.

## Previews

`--preview <FOLDER>` writes a picture of every image, to check a bake without a browser. `cloud.png` gives `cloud.preview.png`, in the same folders as under `--out`.

![The preview of a flipbook of 4×2 frames, with a convex polygon around the sprite of each frame](images/preview.png)

*The preview of eight frames of `impostor.png`, cut out of the atlas and baked with `--slices 4x2`.*

- The image is drawn on a checkerboard, so that transparency shows.
- Grey lines are drawn between the frames of a flipbook.
- The geometry is drawn in pink: filled lightly, with a bright line around it and faint lines between its triangles.
- With `--accumulate`, the one geometry is drawn over every frame.
- For a `.strips` file, the quads are drawn as they are read back from the table, rounding included.
- An image whose longer side is 512 pixels or less is enlarged a whole number of times, as far as 1024 pixels allow: a 128×128 image gives a preview of 1024×1024. A larger image keeps its size, so the preview of a 2048×2048 atlas is a file of a few megabytes.
- The preview of a large atlas is hard to read once a viewer shrinks it to fit. [Cut a few frames out of it](#look-at-a-few-frames-of-a-large-atlas).
- Previews are written again at every bake, even when the baked file is unchanged. They are not written with `--dry-run` or `--check`.

## `diet-sprite inspect`

```
diet-sprite inspect <FILE>
```

Prints what a `.strips` file contains, as JSON. `<FILE>` is a file written by `bake --format strips`, of either version of the format.

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --format strips --out baked/
diet-sprite inspect baked/impostor.strips
```

```
{
  "file":"baked/impostor.strips",
  "version":1,
  "columns":16,
  "rows":16,
  "frameCount":256,
  "strips":8,
  "bits":8,
  "frameHeight":128,
  "top":21,
  "height":87,
  "quadShape":"rectangle",
  "cuts":[21,32,43,54,65,75,86,97,108],
  "areaSaved":0.808268707873774,
  "frames":[
    [[0,0],[0.49019607843137253,0.7843137254901961],[0.2235294117647059,0.8235294117647058], ...],
    ...
  ]
}
```

| Field | |
| --- | --- |
| `version` | 1 for a `DSQ1` file, 2 for a `DSQ2` file. |
| `columns`, `rows`, `frameCount`, `strips`, `bits`, `frameHeight` | The header of the file, described in the [`.strips` format](strips-format.md). |
| `top`, `height` | The first row of the first strip, and the rows that the strips cover together. Stored in a version 1 file, worked out from `cuts` for version 2. |
| `quadShape` | `"rectangle"` when a strip has 2 numbers, `"trapezoid"` when it has 4. |
| `cuts` | The row where each strip starts, then the row where the last one ends: `strips + 1` rows. Stored in a version 2 file, worked out from `top` and `height` for version 1. |
| `areaSaved` | The share of the frames that the strips do not cover. Calculated from the table. |
| `frames` | One list per frame, with the numbers of every strip as fractions of the width of a frame: `[left, right]` for a rectangle, `[leftTop, rightTop, leftBottom, rightBottom]` for a trapezoid. |

## Recipes

### Bake a folder, and the folders inside it

```bash
diet-sprite bake app/assets/ --out baked/
```

- Only the `.png` files directly in the folder are baked. Add `--recursive` for the folders inside it.
- Several folders and images can be given at once.
- Without `--out`, each file is written next to its image.

The repository has a single folder of images. The next recipes use a folder made from them:

```bash
mkdir -p sprites/fx sprites/clouds
cp app/assets/cloud.png sprites/cloud.png
cp app/assets/smoke.png sprites/clouds/smoke.png
cp app/assets/impostor.png sprites/fx/impostor_16x16.png
cp app/assets/depth_1.png sprites/fx/depth.png
```

```bash
diet-sprite bake sprites/ --recursive --out baked-sprites/
```

```
warning: sprites/fx/depth.png was baked as a single sprite, but its solid pixels are in 16x16 groups apart from each other: if it is a flipbook, bake it with --slices 16x16
warning: sprites/fx/impostor_16x16.png was baked as a single sprite, but its name ends with 16x16: if it is a flipbook, bake it with --slices 16x16 or --slices name
image                          slices  frame      shape  geometries  vertices  saved  output
sprites/cloud.png              1x1     256x256    hull            1         8  23.8%  cloud.json              new
sprites/clouds/smoke.png       1x1     479x438    hull            1         8  26.3%  clouds/smoke.json       new
sprites/fx/depth.png           1x1     2048x2048  hull            1         8   4.2%  fx/depth.json           new
sprites/fx/impostor_16x16.png  1x1     2048x2048  hull            1         8   5.5%  fx/impostor_16x16.json  new
4 of 4 images baked in 9.6 ms: 32 vertices, 5.5% of the pixels saved, 4 new, 0 changed, 0 unchanged
files are in baked-sprites/
```

The folders of `sprites/` are kept under `baked-sprites/`.

### Sprites and flipbooks in the same folder

Put the frames of each flipbook in its name, and bake with `--slices name`:

```bash
diet-sprite bake sprites/ --recursive --slices name --out baked-sprites/
```

```
image                          slices  frame      shape  geometries  vertices  saved  output
sprites/cloud.png              1x1     256x256    hull            1         8  23.8%  cloud.json              unchanged
sprites/clouds/smoke.png       1x1     479x438    hull            1         8  26.3%  clouds/smoke.json       unchanged
sprites/fx/depth.png           1x1     2048x2048  hull            1         8   4.2%  fx/depth.json           unchanged
sprites/fx/impostor_16x16.png  16x16   128x128    hull          256      2048  82.4%  fx/impostor_16x16.json  changed
4 of 4 images baked in 9.3 ms: 2072 vertices, 42.7% of the pixels saved, 0 new, 1 changed, 3 unchanged
files are in baked-sprites/
```

`impostor_16x16.png` is cut in 16×16. `depth.png` has no frames in its name and stays a single sprite. With `--slices name`, the tool no longer guesses, so there is no warning for it.

### Different options for some images

Write the rules in a file. This one is `sprites/bake.txt`, the example of [the overrides file](#options-per-image-the-overrides-file):

```text
# sprites/bake.txt
*_16x16.png    --slices 16x16
fx/depth.png   --slices 16x16 --format strips --split shared
clouds/**      --algorithm quads --quads 6 --padding 1
```

```bash
diet-sprite bake sprites/ --recursive --overrides sprites/bake.txt --out baked-sprites/
```

```
image                          slices  frame    shape  geometries  vertices  saved  output
sprites/cloud.png              1x1     256x256  hull            1         8  23.8%  cloud.json              unchanged
sprites/clouds/smoke.png       1x1     479x438  quads           1        24  26.3%  clouds/smoke.json       changed
sprites/fx/depth.png           16x16   128x128  quads         256      8192  63.2%  fx/depth.strips         new
sprites/fx/impostor_16x16.png  16x16   128x128  hull          256      2048  82.4%  fx/impostor_16x16.json  unchanged
4 of 4 images baked in 13.1 ms: 10272 vertices, 71.3% of the pixels saved, 1 new, 1 changed, 2 unchanged
files are in baked-sprites/
```

- `cloud.png` matches no rule and keeps the options of the command line.
- `clouds/smoke.png` is now 6 stacked quads.
- `fx/depth.png` is now a `.strips` file. Its old `fx/depth.json` is still in `baked-sprites/`: nothing is deleted.
- `fx/impostor_16x16.png` gets the same frames as its name gave it before, and its file is the same.

### Check in CI that the baked files are up to date

Commit the baked files, and run the bake with `--check` in CI:

```bash
diet-sprite bake sprites/ --recursive --overrides sprites/bake.txt --out baked-sprites/ --check
```

```
image                          slices  frame    shape  geometries  vertices  saved  output
sprites/cloud.png              1x1     256x256  hull            1         8  23.8%  cloud.json              unchanged
sprites/clouds/smoke.png       1x1     479x438  quads           1        24  26.3%  clouds/smoke.json       unchanged
sprites/fx/depth.png           16x16   128x128  quads         256      8192  63.2%  fx/depth.strips         unchanged
sprites/fx/impostor_16x16.png  16x16   128x128  hull          256      2048  82.4%  fx/impostor_16x16.json  unchanged
4 of 4 images baked in 12.3 ms: 10272 vertices, 71.3% of the pixels saved, 0 new, 0 changed, 4 unchanged
check: nothing was written in baked-sprites/
```

The exit status is 0. It is 1 when a file would be written differently, because an image or an option changed. Here the polygons are asked for 6 vertices:

```bash
diet-sprite bake sprites/ --recursive --overrides sprites/bake.txt --out baked-sprites/ --vertices 6 --check
```

```
image                          slices  frame    shape  geometries  vertices  saved  output
sprites/cloud.png              1x1     256x256  hull            1         6  21.0%  cloud.json              changed
sprites/clouds/smoke.png       1x1     479x438  quads           1        24  26.3%  clouds/smoke.json       unchanged
sprites/fx/depth.png           16x16   128x128  quads         256      8192  63.2%  fx/depth.strips         unchanged
sprites/fx/impostor_16x16.png  16x16   128x128  hull          256      1536  82.2%  fx/impostor_16x16.json  changed
4 of 4 images baked in 12.5 ms: 9758 vertices, 71.2% of the pixels saved, 0 new, 2 changed, 2 unchanged
check: nothing was written in baked-sprites/
error: 2 of 4 files are missing or not up to date: the same call without --check writes them
```

`--dry-run` prints the same report and always exits with status 0 when every image can be baked.

The check compares files, not options. A change of an option that gives the same files passes: with `--threshold 0.011` in place of `--vertices 6`, every file is `unchanged` and the exit status is 0. No pixel has an alpha between the default of 0.01 and 0.011, so the solid pixels are the same.

### Look at what was baked

```bash
diet-sprite bake sprites/ --recursive --overrides sprites/bake.txt --out baked-sprites/ --preview previews/
```

This writes `previews/cloud.preview.png`, `previews/clouds/smoke.preview.png`, `previews/fx/depth.preview.png` and `previews/fx/impostor_16x16.preview.png`. See [Previews](#previews).

### Look at a few frames of a large atlas

The preview of a 2048×2048 atlas of 256 frames is too large to read in a viewer that shrinks it. Cut the frames you want out of it. A preview of a large image has the size of the image, so a frame is where it is in the atlas. This cuts the 4×2 frames that start at column 2, row 6, which are 128 pixels each:

```bash
# ImageMagick 7, on any system: <width>x<height>+<left>+<top>
magick previews/fx/impostor_16x16.preview.png -crop 512x256+256+768 +repage frames.png

# sips, which comes with macOS: <height> <width>, then <top> <left>
sips -c 256 512 --cropOffset 768 256 previews/fx/impostor_16x16.preview.png --out frames.png
```

- `sips` does not cut from the top left corner: with `--cropOffset 0 0` it cuts the middle of the image. Use ImageMagick for these frames.
- With ImageMagick 6, the command is `convert` in place of `magick`.
- To see the frames larger, cut them out of the atlas itself in the same way and bake the piece with its own `--slices`, `4x2` here: a piece of 512 pixels or less gives an enlarged preview. The piece is then a flipbook of its own. With `--split shared`, `--split grid`, `--cover-next-frame` or `--accumulate`, its geometry is not the one of the whole atlas.

### Stacked quads, for a tree or another concave sprite

```bash
diet-sprite bake app/assets/cloud.png --algorithm quads --quads 6 --padding 1 --out baked/
```

Six stacked quads, with a pixel around the sprite for texture filtering. The repository has no image of a tree, so a cloud stands in. Add `--quad-shape trapezoid` for quads whose sides lean to follow the sprite:

```bash
diet-sprite bake app/assets/cloud.png --algorithm quads --quads 6 --padding 1 --quad-shape trapezoid --out baked/
```

On `cloud.png` the rectangles save 21.3% of the area and the trapezoids 25.5%, with the same 24 vertices.

### Bake a flipbook

One geometry per frame:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --out baked/
```

For a flipbook that blends from a frame to the next, each geometry has to cover the next frame too:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --cover-next-frame --out baked/
```

One geometry for the whole flipbook:

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --accumulate --out baked/
```

On `impostor.png` these save 82.4%, 79.9% and 63.0% of the area.

The size of the image has to be a whole number of frames. A 1024×1024 image cannot be cut in `5x5`:

```
app/assets/explosion.png  failed: 1024x1024 pixels can't be cut in 5x5 frames of whole pixels
```

### The same cuts for every frame of a flipbook

With `--split grid` and `--split shared`, every frame has the same number of quads, on the same rows. Only the left and right of each quad change from a frame to the next, so one mesh can play the flipbook by moving its vertices.

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --algorithm quads --quads 6 --split shared --quad-shape trapezoid --out baked/
```

- `grid` cuts at equal heights. `shared` picks the rows where the frames together have the smallest area, and takes longer to bake.
- The rows are in the `.json` file: `gridRows` for `grid`, `cuts` for `shared`. See the [`.json` format](json-format.md).

On `impostor.png` with 6 quads: `grid` saves 80.3% as rectangles and 82.3% as trapezoids, `shared` saves 80.7% and 82.6%.

### Bake a flipbook to a `.strips` file

A `.strips` file stores the same quads as `--split grid` or `--split shared`, with two numbers per quad, or four for a trapezoid. It is much smaller than the `.json` file and can be read in a vertex shader.

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --format strips --out baked/
```

```
image                    slices  frame    shape  geometries  vertices  saved  output
app/assets/impostor.png  16x16   128x128  quads         256      8192  80.8%  impostor.strips  unchanged
1 of 1 images baked in 7.1 ms: 8192 vertices, 80.8% of the pixels saved, 0 new, 0 changed, 1 unchanged
files are in baked/
```

The file is 4116 bytes: a header of 20 bytes, then 2 bytes for each of the 8 strips of each of the 256 frames. It is `unchanged` because the [`inspect` example](#diet-sprite-inspect) above already baked it.

| Call, after `--format strips` | Version | Bytes for 256 frames of 8 strips | Area saved on `impostor.png` |
| --- | --- | --- | --- |
| nothing more | `DSQ1` | 4116 | 80.8% |
| `--split shared` | `DSQ2` | 4132 | 81.6% |
| `--quad-shape trapezoid` | `DSQ2` | 8228 | 82.7% |
| `--split shared --quad-shape trapezoid` | `DSQ2` | 8228 | 83.1% |
| `--bits 16` | `DSQ1` | 8212 | 81.1% |
| `--bits 4` | `DSQ1` | 2068 | 77.3% |

- The second version of the format, `DSQ2`, is only written when the first cannot hold the quads: for `--split shared` and for `--quad-shape trapezoid`. A reader has to know both. See the [`.strips` format](strips-format.md).
- With `--bits 16` the numbers are exact and take 2 bytes each. With `--bits 4` they take half a byte each and the quads are wider: see [4, 8 or 16 bits](strips-format.md#4-8-or-16-bits).
- `--accumulate`, `--cover-next-frame`, `--padding`, `--quads` and `--grid-rows` work with `--format strips`.
- A flipbook that blends its frames, or an impostor that blends three views, does not need `--cover-next-frame` in a `.strips` file: the vertex shader that reads the file can [cover several frames](strips-format.md#cover-several-frames).

```bash
diet-sprite bake app/assets/impostor.png --slices 16x16 --format strips --split shared --quad-shape trapezoid --out baked/
```

### Sprites without an alpha channel

For sprites on a black background, measure how bright a pixel is. The repository has no such image, so `smoke.png` stands in:

```bash
diet-sprite bake app/assets/smoke.png --filter luminance --threshold 0.1 --out baked/
```

For sprites on a background of one color, name the color. The `#` is optional. A pixel matches the color when its distance to it is the threshold or less:

```bash
diet-sprite bake app/assets/explosion.png --transparent-color ffffff --threshold 0.05 --out baked/
```

`luminance` and `value` do not look at alpha, but [colors are read as a browser reads them](#colors-are-read-as-a-browser-reads-them): a fully transparent pixel is black.

### Use it in a build step

Ask for the report, and check the exit status:

```bash
diet-sprite bake app/assets/ --out baked/ --json > report.json
```

The report goes to a file outside `baked/`: the shell opens it before the command runs, and `baked/` is not there yet on the first bake.

The exit status is 0 when every image was baked. When some images fail, the others are still baked, the failures are in the report, and the exit status is 1. A script can read the report to tell what happened:

```js
// check-report.mjs
import { readFileSync } from "node:fs";

const report = JSON.parse(readFileSync("baked/report.json", "utf8"));

for (const warning of report.warnings) console.warn(warning);

for (const image of report.images) {
  if (image.error) console.error(`${image.image}: ${image.error}`);
  else console.log(`${image.output}: ${image.status}, ${(image.areaSaved * 100).toFixed(1)}% saved`);
}

process.exitCode = report.failed > 0 ? 1 : 0;
```

## The report

### As text

A table with a line per image that was baked, then the total. Failures and warnings go to the standard error, everything else to the standard output.

| Column | |
| --- | --- |
| `image` | The path of the image. |
| `slices` | The frames it was cut in, columns then rows. |
| `frame` | The size of a frame, in pixels. |
| `shape` | `hull` for a convex polygon, `quads` for stacked rectangles, `trapezoids` for stacked quads with `--quad-shape trapezoid`. |
| `geometries` | One per frame, or 1 with `--accumulate`. |
| `vertices` | The vertices of all the geometries together. For a `.strips` file, 4 for every strip of every frame. |
| `saved` | The share of the area that is not drawn, averaged over the geometries. |
| `output` | The path of the file from the folder of `--out`, or its name next to the image. |
| last word | What happened to the file: `new`, `changed` or `unchanged`. With `--dry-run` and `--check`, what would happen. |

The total gives the vertices of every image together, and the share of the pixels of all the images that is saved: a large atlas counts for more than a small sprite.

A warning is also a hint:

| Warning | When |
| --- | --- |
| `... was baked as a single sprite, but its name ends with 16x16` | No `--slices` was given, the name of the image ends with frames, and its size is a whole number of them. |
| `... was baked as a single sprite, but its solid pixels are in 16x16 groups apart from each other` | No `--slices` was given, and the solid pixels are in at least 4 groups that each fit a cell of a grid. |
| `--accumulate did nothing for ...`, `--cover-next-frame did nothing for ...` | The image has a single frame. |
| `... of the folders inside ... have images that were not baked` | A folder was given without `--recursive`. |
| `file:line: no image matches ...` | A rule of the overrides file matched nothing. |

### As JSON

With `--json`, the standard output is one JSON object instead of the table. Warnings are in the object, and are still printed on the standard error. Failures are in the object only: the standard error just has the last line, which counts them.

```bash
diet-sprite bake app/assets/cloud.png missing.png --out baked/ --json
```

```json
{
  "baked":1,
  "failed":1,
  "milliseconds":0.6,
  "dryRun":false,
  "new":0,
  "changed":0,
  "unchanged":1,
  "vertices":8,
  "areaSaved":0.2381716881534588,
  "warnings":[],
  "images":[
    {"image":"app/assets/cloud.png","output":"baked/cloud.json","geometries":1,"vertices":8,"areaSaved":0.2381716881534588,"slices":[1,1],"frameSize":[256,256],"status":"unchanged","algorithm":"convex-hull"},
    {"image":"missing.png","error":"there is no file or folder at this path"}
  ]
}
```

The standard error also has `error: 1 of 2 images could not be baked`, and the exit status is 1. `cloud.json` is `unchanged` because the recipes above already baked it.

Fields may be added later. None is renamed or removed.

| Field | |
| --- | --- |
| `baked` | The number of images that were baked, or would be with `--dry-run`. |
| `failed` | The number of images that could not be. |
| `milliseconds` | The time it took to bake every image. |
| `dryRun` | `true` when nothing was written: `--dry-run` and `--check`. |
| `new` | The files that were not there before. |
| `changed` | The files that had something else in them. |
| `unchanged` | The files that were left untouched. |
| `vertices` | The vertices of every geometry of every image. |
| `areaSaved` | The share of the pixels of the baked images that is not drawn, up to 1. Every pixel counts the same, so a large atlas weighs more than a small sprite. |
| `warnings` | The warnings, as text. Also the reason when there was no image to bake. |
| `images` | One entry per image, in the order they were given. Images from a folder are sorted by name. |
| `images[].image` | The path of the image. |
| `images[].output` | The whole path of the file. |
| `images[].geometries` | The number of geometries in the file: one per frame, or 1 with `--accumulate`. |
| `images[].vertices` | The vertices of all the geometries together. For a `.strips` file, 4 for every strip of every frame. |
| `images[].areaSaved` | The share of the area that is not drawn, from 0 to 1, averaged over the geometries. Negative when the geometry is larger than the frame, which happens with triangles. |
| `images[].slices` | The frames the image was cut in, as `[columns, rows]`. |
| `images[].frameSize` | The size of a frame, as `[width, height]` in pixels. |
| `images[].status` | `"new"`, `"changed"` or `"unchanged"`. |
| `images[].algorithm` | `"convex-hull"` or `"stacked-quads"`. |
| `images[].split` | Only for stacked quads: `"optimal"`, `"uniform"`, `"grid"` or `"shared"`. |
| `images[].quadShape` | Only for stacked quads: `"rectangle"` or `"trapezoid"`. |
| `images[].stripsVersion` | Only for a `.strips` file: 1 or 2. |
| `images[].preview` | Only with `--preview`: the path of the preview. |
| `images[].error` | Why the image could not be baked. An entry has either this or the other fields. |

## Exit status

| Status | When |
| --- | --- |
| 0 | Every image was baked. With `--check`: every file is there and up to date. |
| 1 | Some images could not be baked, or there was no image. The others were still baked. With `--check`: a file is missing or would change. Also when `inspect` cannot read its file. |
| 2 | The call is wrong and nothing was baked: an option, a line of the overrides file, or two images that would be written to the same file. |

## Limits

- **Only `.png` images.** In a folder, other files are skipped. An image given by name that is not a PNG fails.
- **Frames of whole pixels.** The width and height of the image have to be multiples of the `--slices`. The [library](api.md) does not have this limit.
- **No number of the header of a `.strips` file is over 65535.** A flipbook with more frames, or frames higher than that, is refused: `--slices 256x256 --format strips` fails for that image. See its [format](strips-format.md).
- **Old files are not cleaned up.** See [files that do not change](#files-that-do-not-change-are-not-written-again).
- **Previews are not checked** by `--check`, and are written again at every bake.
