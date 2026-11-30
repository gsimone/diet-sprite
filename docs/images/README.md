# Figures

The pictures of the documentation. All of them are [previews](../cli.md#previews) written by `diet-sprite bake --preview`, from pieces of `app/assets/impostor.png`. Nothing was drawn or edited by hand.

| File | Used in | What it shows |
| --- | --- | --- |
| `shape-polygon.png` | [README](../../README.md#choosing-a-shape) | One frame, as a convex polygon of 8 vertices. |
| `shape-rectangles.png` | [README](../../README.md#choosing-a-shape) | The same frame, as 4 stacked quads. |
| `shape-trapezoids.png` | [README](../../README.md#choosing-a-shape) | The same frame, as 4 stacked quads with `--quad-shape trapezoid`. |
| `cuts-grid.png` | [README](../../README.md#where-the-stacked-quads-are-cut) | Four frames with 4 quads each, cut with `--split grid`. |
| `cuts-shared.png` | [README](../../README.md#where-the-stacked-quads-are-cut) | The same four frames, cut with `--split shared`. |
| `strips-trapezoids.png` | [`.strips` format](../strips-format.md) | The same four frames as a `.strips` file with 4 values per strip, drawn as it is read back. |
| `preview.png` | [Command line reference](../cli.md#previews) | Eight frames as a flipbook of 4×2, with the default polygon of 8 vertices. |

## Make them again

Run this from the root of the repository, after a change to an algorithm or to the previews. It needs `diet-sprite` on the `PATH`, `sips`, which comes with macOS, and `magick`, which is [ImageMagick](https://imagemagick.org) 7.

```bash
T=$(mktemp -d)

# One frame of impostor.png: column 0, row 6, cut down to the 64x64 pixels around the sprite.
# Enlarged 9 times without smoothing, so that the lines of the preview are thick enough to read.
sips -c 64 64 --cropOffset 800 32 app/assets/impostor.png --out $T/dragon64.png
magick $T/dragon64.png -scale 900% $T/dragon.png

diet-sprite bake $T/dragon.png --vertices 8 --out $T/polygon --preview $T/polygon
diet-sprite bake $T/dragon.png --algorithm quads --quads 4 --out $T/rectangles --preview $T/rectangles
diet-sprite bake $T/dragon.png --algorithm quads --quads 4 --quad-shape trapezoid --out $T/trapezoids --preview $T/trapezoids

cp $T/polygon/dragon.preview.png docs/images/shape-polygon.png
cp $T/rectangles/dragon.preview.png docs/images/shape-rectangles.png
cp $T/trapezoids/dragon.preview.png docs/images/shape-trapezoids.png

# Four frames of impostor.png: columns 2 to 5 of row 6, as a flipbook of 4x1 frames of 128x128.
sips -c 128 512 --cropOffset 768 256 app/assets/impostor.png --out $T/frames.png

diet-sprite bake $T/frames.png --slices 4x1 --algorithm quads --quads 4 --split grid --out $T/grid --preview $T/grid
diet-sprite bake $T/frames.png --slices 4x1 --algorithm quads --quads 4 --split shared --out $T/shared --preview $T/shared
diet-sprite bake $T/frames.png --slices 4x1 --format strips --quads 4 --split shared --quad-shape trapezoid --out $T/strips --preview $T/strips

cp $T/grid/frames.preview.png docs/images/cuts-grid.png
cp $T/shared/frames.preview.png docs/images/cuts-shared.png
cp $T/strips/frames.preview.png docs/images/strips-trapezoids.png

# Eight frames of impostor.png: columns 2 to 5 of rows 6 and 7, as a flipbook of 4x2 frames.
sips -c 256 512 --cropOffset 768 256 app/assets/impostor.png --out $T/flipbook.png

diet-sprite bake $T/flipbook.png --slices 4x2 --out $T/preview --preview $T/preview

cp $T/preview/flipbook.preview.png docs/images/preview.png
```

- `sips -c <height> <width> --cropOffset <top> <left>` cuts a piece out of an image. A frame of `impostor.png` is 128×128 pixels.
- The numbers in the captions come from the report of these commands: the first three save 49.3%, 53.1% and 56.2% of the area, `grid` saves 82.5% and `shared` 84.3%.
- Each picture is under 150 KB. A preview is 1024 pixels wide at most for these pieces, and the enlarged frame gives a preview of 576×576.
