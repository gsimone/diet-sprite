# Measurements

How much each shape draws, on the sample images of the repository. Use it to pick a shape and a number of vertices. The pictures of the shapes are in [choosing a shape](../README.md#choosing-a-shape).

- [How to read the numbers](#how-to-read-the-numbers)
- [Run it yourself](#run-it-yourself)
- [Convex polygon](#convex-polygon)
- [Stacked quads: rectangles or trapezoids](#stacked-quads-rectangles-or-trapezoids)
- [The same cuts in every frame: grid or shared](#the-same-cuts-in-every-frame-grid-or-shared)
- [What the flipbook options cost](#what-the-flipbook-options-cost)
- [Time](#time)
- [Measured and not kept](#measured-and-not-kept)

## How to read the numbers

Every number is an **overdraw**: the area of the geometry divided by the number of solid pixels.

- 1.00 is a geometry that draws nothing but the sprite. No geometry gets there.
- 1.25 draws a quarter more pixels than the sprite has.
- The **full quad** column is what is drawn without `diet-sprite`: the whole frame.

Overdraw does not depend on how much of the frame the sprite fills, so it compares shapes across images. The "area saved" of the command line does: `saved = 1 - overdraw * solid`, where `solid` is the share of solid pixels in the table below.

For a flipbook, the areas of all the frames are added, then divided by the solid pixels of all the frames.

| Atlas | Frames | Frame, pixels | Solid pixels | Threshold | Full quad |
| --- | ---: | ---: | ---: | ---: | ---: |
| `cloud.png`, 1 sprite | 1 | 256×256 | 66.6% | 0.01 | 1.5020 |
| `smoke.png`, 1 sprite | 1 | 479×438 | 46.3% | 0.1 | 2.1591 |
| `explosion.png`, 5×5 | 25 | 204×204 | 31.7% | 0.01 | 3.1565 |
| `splos.png`, 8×8 | 64 | 62×62 | 11.6% | 0.5 | 8.6213 |
| `impostor.png`, 16×16 | 256 | 128×128 | 13.2% | 0.5 | 7.5744 |
| `depth_1.png`, 16×16 | 256 | 128×128 | 29.5% | 0.5 | 3.3878 |

The threshold is the one the harness uses. `impostor.png` and `depth_1.png` only have pixels that are fully transparent or fully opaque, so they give the same geometry with any threshold: the other pages bake them with the default.

`explosion.png` and `splos.png` are not a whole number of frames wide. The harness cuts them where the frames start and drops the fraction of a pixel at the end of each. The command line refuses to cut them, and the library lets the canvas resample them, so these two rows only come from the harness.

## Run it yourself

```bash
cd rust && cargo run --release --example measure -- --fast
```

This prints a line per atlas and setting. The tables of this page are the `overdraw` column, copied as printed.

```
asset           setting                frames  verts  overdraw    worst   bake ms   geom ms
# cloud 1x1: 256x256 in 1 frames of 256x256, 66.6% solid
cloud 1x1       hull 3                      1    3.0    1.7255    1.726     0.000     0.000
cloud 1x1       hull 4                      1    4.0    1.3788    1.379     0.000     0.000
...
```

| Argument | |
| --- | --- |
| `--fast` | Skip the timings. Without it the run takes about a minute and fills the two `ms` columns. |
| `--only <TEXT>` | Keep the lines whose asset or setting contains the text: `--only impostor`, `--only shared`. |
| `--dump <FILE>` | Write the area of the geometry of every frame, and a hash of its buffers, to compare a later run against. |
| `--compare <FILE>` | Read such a file and add columns: the frames whose geometry got larger and by how many pixels, the overdraw there was, and the frames whose buffers changed. |
| a folder | The folder of the images, `app/assets` by default. |

| Column | |
| --- | --- |
| `verts` | The vertices of a frame, on average. |
| `overdraw` | As above, over all the frames. |
| `worst` | The overdraw of the frame where it is the highest. |
| `bake ms` | The time to make every geometry of the atlas from its pixels. |
| `geom ms` | The part of it that is spent after the pixels were scanned. |

In the settings, `hull` is the convex polygon, `quads` is stacked rectangles and `traps` is stacked trapezoids. `grid` is cut over the rows that the frames use, as the command line does by default. `+next` covers the next frame, `pad 2` has 2 pixels of padding, `outside` has `stayInside` off.

The harness has no `--help`: what it takes is written at the top of [`rust/examples/measure.rs`](../rust/examples/measure.rs). An argument that it does not know is taken as the folder of the images.

## Convex polygon

One geometry per frame, kept inside the frame.

| Atlas | Full quad | 3 vertices | 4 vertices | 5 vertices | 6 vertices | 8 vertices | 16 vertices |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `cloud.png`, 1 sprite | 1.5020 | 1.7255 | 1.3788 | 1.2345 | 1.1864 | 1.1443 | 1.1157 |
| `smoke.png`, 1 sprite | 2.1591 | 1.7121 | 1.4032 | 1.2674 | 1.2036 | 1.1461 | 1.1264 |
| `explosion.png`, 5×5 | 3.1565 | 1.8246 | 1.5481 | 1.2621 | 1.1838 | 1.1441 | 1.1311 |
| `splos.png`, 8×8 | 8.6213 | 1.8473 | 1.4255 | 1.2989 | 1.2555 | 1.2289 | 1.2154 |
| `impostor.png`, 16×16 | 7.5744 | 1.9736 | 1.5036 | 1.3686 | 1.3463 | 1.3309 | 1.3246 |
| `depth_1.png`, 16×16 | 3.3878 | 1.4743 | 1.2954 | 1.1780 | 1.1577 | 1.1400 | 1.1300 |

- **The first vertices count the most.** The fourth takes 0.18 to 0.47 off the overdraw, the fifth 0.12 to 0.29, the sixth 0.02 to 0.08.
- **8 is close to the end.** Going from 8 to 16 vertices takes off 0.03 at most. What is left is the concave part of the sprite, which no convex polygon reaches.
- **A triangle is rarely worth it.** On `cloud.png` it draws more than the full quad. It is also the only polygon that leaves the frame.

With `stayInside` off, the polygon is free to leave the frame. It only matters with few vertices, and not on every atlas:

| Atlas | 4 vertices | 4, `stayInside` off | 8 vertices | 8, `stayInside` off |
| --- | ---: | ---: | ---: | ---: |
| `cloud.png`, 1 sprite | 1.3788 | 1.3260 | 1.1443 | 1.1335 |
| `smoke.png`, 1 sprite | 1.4032 | 1.3850 | 1.1461 | 1.1461 |
| `explosion.png`, 5×5 | 1.5481 | 1.3004 | 1.1441 | 1.1432 |
| `splos.png`, 8×8 | 1.4255 | 1.4252 | 1.2289 | 1.2289 |
| `impostor.png`, 16×16 | 1.5036 | 1.5033 | 1.3309 | 1.3309 |
| `depth_1.png`, 16×16 | 1.2954 | 1.2591 | 1.1400 | 1.1399 |

## Stacked quads: rectangles or trapezoids

One geometry per frame, cut where it is the smallest for that frame (`optimal`), unless the column says `uniform`. A quad is 4 vertices, so 4 quads are 16 vertices and 8 quads are 32.

| Atlas | 4 rectangles | 4 trapezoids | 8 rectangles | 8 trapezoids | 8 rectangles, `uniform` | 8 trapezoids, `uniform` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `cloud.png`, 1 sprite | 1.2062 | 1.1231 | 1.1276 | 1.0739 | 1.1933 | 1.1075 |
| `smoke.png`, 1 sprite | 1.2075 | 1.1114 | 1.1090 | 1.0584 | 1.1911 | 1.0953 |
| `explosion.png`, 5×5 | 1.2427 | 1.1120 | 1.1306 | 1.0611 | 1.1900 | 1.0901 |
| `splos.png`, 8×8 | 1.2402 | 1.1502 | 1.1158 | 1.0836 | 1.1888 | 1.1282 |
| `impostor.png`, 16×16 | 1.3122 | 1.2290 | 1.1916 | 1.1520 | 1.2921 | 1.2057 |
| `depth_1.png`, 16×16 | 1.1951 | 1.0823 | 1.1038 | 1.0409 | 1.1576 | 1.0641 |

- **Trapezoids draw less than rectangles on every atlas**, with the same vertices: 0.08 to 0.13 less with 4 quads, 0.03 to 0.07 less with 8.
- **4 trapezoids draw about as much as 8 rectangles**, with half the vertices: within 0.04 of them on every atlas.
- **Against the polygon:** 4 rectangles (16 vertices) draw more than a polygon of 8 vertices on five of the six atlases. 4 trapezoids draw less than it on all six. The polygon is the better use of few vertices on round sprites, and the quads take over when the sprite is concave or when more vertices are allowed.

## The same cuts in every frame: grid or shared

Here every frame has the same number of quads on the same rows, which is what a flipbook played by moving vertices needs, and what a [`.strips` file](strips-format.md) stores. `grid` cuts at equal heights and `shared` picks the cuts for all the frames together. The `optimal` columns are the per-frame cuts of the table above, for comparison: they are what is given up to have the same rows in every frame.

4 quads, 16 vertices per frame:

| Atlas | `grid`, rectangles | `grid`, trapezoids | `shared`, rectangles | `shared`, trapezoids | `optimal`, rectangles | `optimal`, trapezoids |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `explosion.png`, 5×5 | 1.6115 | 1.2587 | 1.4515 | 1.2158 | 1.2427 | 1.1120 |
| `splos.png`, 8×8 | 1.6802 | 1.3672 | 1.4781 | 1.3147 | 1.2402 | 1.1502 |
| `impostor.png`, 16×16 | 1.8247 | 1.5365 | 1.6385 | 1.4302 | 1.3122 | 1.2290 |
| `depth_1.png`, 16×16 | 1.5503 | 1.2682 | 1.4496 | 1.2416 | 1.1951 | 1.0823 |

8 quads, 32 vertices per frame:

| Atlas | `grid`, rectangles | `grid`, trapezoids | `shared`, rectangles | `shared`, trapezoids | `optimal`, rectangles | `optimal`, trapezoids |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `explosion.png`, 5×5 | 1.2865 | 1.1305 | 1.2444 | 1.1134 | 1.1306 | 1.0611 |
| `splos.png`, 8×8 | 1.2952 | 1.1990 | 1.2552 | 1.1750 | 1.1158 | 1.0836 |
| `impostor.png`, 16×16 | 1.4302 | 1.2925 | 1.3729 | 1.2595 | 1.1916 | 1.1520 |
| `depth_1.png`, 16×16 | 1.2703 | 1.1279 | 1.2326 | 1.1080 | 1.1038 | 1.0409 |

16 quads, 64 vertices per frame:

| Atlas | `grid`, rectangles | `grid`, trapezoids | `shared`, rectangles | `shared`, trapezoids | `optimal`, rectangles | `optimal`, trapezoids |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `explosion.png`, 5×5 | 1.1484 | 1.0744 | 1.1280 | 1.0660 | 1.0660 | 1.0366 |
| `splos.png`, 8×8 | 1.1346 | 1.1035 | 1.1181 | 1.0935 | 1.0464 | 1.0403 |
| `impostor.png`, 16×16 | 1.2621 | 1.1999 | 1.2214 | 1.1735 | 1.1300 | 1.1155 |
| `depth_1.png`, 16×16 | 1.1278 | 1.0638 | 1.1139 | 1.0558 | 1.0495 | 1.0241 |

- **The shape matters more than the cuts.** With 4 quads, going from rectangles to trapezoids takes off 0.28 to 0.35 on the grid. Going from `grid` to `shared` takes off 0.10 to 0.20 for rectangles, and 0.03 to 0.11 for trapezoids.
- **`shared` draws less than `grid` in every cell of these tables**, for the same vertices. It costs bake time, see [Time](#time), and a `.strips` file of the second version.
- **The gain shrinks with more quads.** With 16 quads `shared` takes off 0.01 to 0.04.
- **A grid of trapezoids beats shared rectangles**, at 4, 8 and 16 quads, on the four atlases.

## What the flipbook options cost

| Atlas | Polygon, 8 vertices | covering the next frame | padding 2 | 8 trapezoids, `shared` | covering the next frame |
| --- | ---: | ---: | ---: | ---: | ---: |
| `explosion.png`, 5×5 | 1.1441 | 1.2154 | 1.2428 | 1.1134 | 1.1785 |
| `splos.png`, 8×8 | 1.2289 | 1.2826 | 1.7375 | 1.1750 | 1.2253 |
| `impostor.png`, 16×16 | 1.3309 | 1.5190 | 1.5741 | 1.2595 | 1.4422 |
| `depth_1.png`, 16×16 | 1.1400 | 1.2284 | 1.2956 | 1.1080 | 1.1897 |

- **Covering the next frame** costs 0.05 to 0.19. It costs the most on `impostor.png`, where the sprite changes the most from a frame to the next.
- **Padding costs the most on small frames.** 2 pixels around a sprite in a 62×62 frame are a large part of it.

## Time

The time to bake every frame of an atlas, in milliseconds, on one core of an Apple M4 Pro, in native code. The WebAssembly module of the library runs the same code, slower. Take the ratios, not the numbers.

| 256 frames of 128×128 | `impostor.png` | `depth_1.png` |
| --- | ---: | ---: |
| Polygon, 4 vertices | 2.3 | 4.7 |
| Polygon, 8 vertices | 1.8 | 2.5 |
| 8 rectangles, `grid` | 1.0 | 1.0 |
| 8 trapezoids, `grid` | 1.4 | 1.5 |
| 8 rectangles, `optimal` | 4.8 | 7.2 |
| 8 trapezoids, `optimal` | 15.1 | 25.2 |
| 8 rectangles, `shared` | 4.1 | 6.0 |
| 8 trapezoids, `shared` | 25.7 | 51.3 |

About 1 ms of each is the scan of the pixels. Picking cuts is what takes time, and picking them for trapezoids takes the most. In the library, the cuts of `quadSplit: "shared"` are found once for a flipbook and [remembered](api.md#reading-pixels), and each geometry made from them is then as fast as with `grid`.

## Measured and not kept

**A strip with shared vertices.** Stacked trapezoids have 4 vertices each, and the bottom of a quad is not the top of the next: there is a step between them. A strip where neighbours share their vertices, so that the two sides are continuous lines, was built and measured. At equal vertex counts it drew less than trapezoids by 0.002 to 0.018 of overdraw. It added about 30 KB to the WebAssembly module and took 2 to 18 times as long to bake. It was dropped: it is not in the library, the command line or the file formats.

These three numbers are from the authors of that experiment. Its code is not in the repository, so the harness cannot reproduce them.
