# Add diet-sprite to this project

You are helping a developer draw sprites with less overdraw, using `diet-sprite`. A sprite is usually drawn on a quad, and much of that quad is transparent: the GPU still shades those pixels. `diet-sprite` reads the image and makes a geometry that covers only the solid pixels. It is a three.js library and a command line tool (`diet-sprite bake`), and both make the same geometry from the same pixels.

Install the library with `npm install --allow-remote=all https://pkg.pr.new/gsimone/diet-sprite/diet-sprite@main three`. The `diet-sprite` that the npm registry has is an older version with another API: if `StackedQuadsGeometry` is not exported, that is the one you have. npm 12 and later refuse a package from a URL: `--allow-remote=all` allows it for this command, and `allow-remote=root` in the `.npmrc` of the project allows it for later calls of `npm install`. Add that line. pnpm needs neither.

Work through the steps in order. Each one ends on a check: move on when it holds.

The documentation is at https://github.com/gsimone/diet-sprite/tree/main/docs. Read the page a step names before you write the code of that step: the code there was run in a browser and compared with a full quad, pixel by pixel.

## 1. Find what is drawn

Read the code before you ask. For every sprite image the project draws, find:

- **What the image holds**: one sprite, a flipbook (a grid of frames, as `columns x rows`), or an octahedral impostor (a grid of views of one object).
- **How its frames change**: they jump, they fade from one to the next, or each instance is on its own frame.
- **How it is drawn**: a `Mesh` on a `PlaneGeometry`, an `InstancedMesh`, a `Sprite`, `Points`, a custom shader, or another engine than three.js.
- **How many are on screen, and how large.** Ask the developer if the code does not tell.
- **Where its alpha comes from**: an alpha channel, a black background with additive blending, or a background of one color.
- **Whether the images are known when the project is built**, or come from users at runtime.

Check: you can write one line per image with these six answers. Ask the developer only for the ones the code does not give.

## 2. Measure before you change anything

The gain depends on the image, so measure it. For each image, make the default geometry and read how much of the quad it no longer draws:

```js
import { DietSpriteGeometry } from "diet-sprite";
import { TextureLoader } from "three";

const texture = await new TextureLoader().loadAsync("cloud.png");
console.log(new DietSpriteGeometry(texture).userData.areaReduction); // 0.238: 23.8% of the quad is not drawn
```

Or without a browser, for a whole folder: `diet-sprite bake assets/ --dry-run` prints the share saved for every image and writes nothing. Give it `--slices 8x8` for a flipbook of 8 columns and 8 rows.

Tell the developer the numbers, and say so plainly when an image is not worth it:

- **Under about 10% saved**: the sprite fills its image. Leave it on its quad.
- **A few pixels on screen each**: the extra vertices cost more than the pixels save.
- **Drawn with `Points`**: a point is always a square. Using a geometry means moving to an `InstancedMesh`, which is a larger change than this one: ask first.

Check: the developer has the share saved for every image, and has agreed on which ones to change.

## 3. Pick the technique

One row per case. Take the first row that fits the image.

| The image | Use | Library | Command line |
| --- | --- | --- | --- |
| One sprite, roughly round or blocky | A convex polygon. Start at 8 vertices and try 6 and 4: keep the fewest that save about as much. | `new DietSpriteGeometry(texture, { vertices: 8 })` | `--vertices 8` (the default) |
| One sprite with a dent or an uneven width: an L, a crescent, a tree on a thin trunk | Stacked trapezoids. A convex polygon keeps the empty corner, quads cut it out. | `new StackedQuadsGeometry(texture, { quads: 6, quadShape: "trapezoid" })` | `--algorithm quads --quads 6 --quad-shape trapezoid` |
| A flipbook whose frames jump | One geometry per frame, swapped with the frame. | `{ slices: [8, 8], indices: [column, row] }` | `--slices 8x8` |
| A flipbook that fades from a frame to the next | The same, with each geometry covering the next frame too. A geometry that only fits its own frame cuts into the next one during the fade. | also `coverNextFrame: true` | also `--cover-next-frame` |
| A flipbook where every instance is on its own frame: instanced particles | One geometry that covers every frame. It saves the least, and nothing has to change per instance. | `{ slices: [8, 8], accumulateSprites: true }` | `--slices 8x8 --accumulate` |
| A flipbook played by one mesh, or by an engine that wants a small table | A `.strips` file: the same stacked quads on the same rows in every frame, moved by a vertex shader. It also covers a fade without being baked for it. | none: it is a baked file | `--slices 8x8 --format strips --split shared` |
| An octahedral impostor | A `.strips` file, with the three views around the camera merged in the vertex shader. | none: it is a baked file | `--slices 16x16 --format strips --split shared --quad-shape trapezoid` |

Two settings apply to every row:

- **No alpha channel.** On a black background, add `filter: "luminance"` and a `threshold` of about 0.1 (`--filter luminance --threshold 0.1`). On a background of one color, add `alphaColor: [r, g, b]` (`--transparent-color RRGGBB`).
- **Polygon or quads, when unsure.** Make both and compare `areaReduction` against the vertices each one has. Quads have 4 vertices each.

When to reach for the less common options:

- `quadSplit: "grid"` or `"shared"` (`--split`) puts the quads on the same rows in every frame, so that one geometry can be kept and its vertices moved. It saves about 3% less of the area than cutting each frame on its own. `shared` saves more than `grid` and takes longer to bake.
- `stayInside: false` (`--no-stay-inside`) lets a polygon of 4 or 5 vertices leave the image, which often makes it smaller. Use it for single sprites only: in a flipbook, the part that leaves the cell shows the neighbouring frames.
- `--bits 4` halves a `.strips` file and draws more empty pixels. `--bits 16` doubles it and is exact. Keep the default of 8 unless the size of the table is the constraint.

Check: every image has one row, and you have told the developer which and why in a line each.

## 4. Pick where the geometry is made

| | In the browser, with the library | In the build, with the command line |
| --- | --- | --- |
| Use it when | The images come from users, or there are only a few. | The images are known when the project is built. |
| It costs | About 55 KB gzipped in the bundle, and a few milliseconds per image after it loads. | A build step, and a Rust toolchain to install the tool. |
| It gives | A `BufferGeometry`. | A `.json` file with positions, uvs and indices per frame, or a `.strips` file. The app loads it without the library. |

The command line tool is installed from a clone of the repository, with `cargo install --path rust`. `diet-sprite bake --help` lists every option.

Check: the developer has agreed to the build step, if there is one.

## 5. Build it

Keep the material, the texture and the transform as they are: the geometry replaces a `PlaneGeometry(1, 1)`. Its positions go from -0.5 to 0.5, and it has `uv` and `normal` attributes. A `Sprite` takes it too: assign `sprite.geometry`. Picking a `Sprite` with a raycaster still tests its full quad.

**In the browser.** Make the geometry once the texture has loaded: the constructor reads the pixels immediately, and throws on a texture that is still loading. Use `loadAsync`, or the callback of `load`.

```js
const texture = await new TextureLoader().loadAsync("smoke.png");
mesh.geometry = new DietSpriteGeometry(texture, { vertices: 6, padding: 1 });
```

For a flipbook, make one geometry per frame up front and swap `mesh.geometry` when the frame changes. The uvs of each geometry already point at its cell, so the material needs no offset.

**In the build.** Bake, serve the files, and load them:

```bash
diet-sprite bake assets/sprites/ --out public/baked/ --slices name
```

`--slices name` reads the frames from file names like `explosion_8x8.png`, so that one call bakes sprites and flipbooks together. Add `--overrides bake.txt` to give some images their own options. The code that turns a baked file into a geometry is in [using baked files in three.js](https://github.com/gsimone/diet-sprite/blob/main/docs/baked-files-in-three.md): copy `loadBaked` for `.json` files, and `decodeStrips` with `meshFromStrips` for `.strips` files. They are recipes to copy into the project, not exports of the package. The `.strips` mesh needs WebGL 2.

**A fade between frames** needs a material that samples two frames: [blend to the next frame](https://github.com/gsimone/diet-sprite/blob/main/docs/api.md#blend-to-the-next-frame).

**An impostor** needs the three views around the camera: `viewsOfImpostor` in [an octahedral impostor](https://github.com/gsimone/diet-sprite/blob/main/docs/baked-files-in-three.md#an-octahedral-impostor). It expects one layout of views, described there: check it against the image before you trust the picture.

**Another engine than three.js** reads the files itself: the [`.json` format](https://github.com/gsimone/diet-sprite/blob/main/docs/json-format.md) is plain arrays, and the [`.strips` format](https://github.com/gsimone/diet-sprite/blob/main/docs/strips-format.md) has a reference decoder and its shaders.

Check: the project builds and the sprites are drawn with the new geometry.

## 6. Make it look the same

A tight geometry can cut what the eye still sees. These three settings decide it:

| What you see | The cause | The fix |
| --- | --- | --- |
| A hard edge around a soft sprite, like smoke | The default `threshold` of 0.01 leaves out the faintest pixels, and a higher one cuts further in. | Lower `threshold`. With 0, every pixel that is not fully transparent is kept. |
| The edge is clipped when the sprite is drawn small, or looks cut by a pixel | Texture filtering and mipmaps spread the sprite past its solid pixels. | `padding: 1` for a sprite at its own size. For a sprite drawn N times smaller with mipmaps, up to N. |
| The geometry covers the whole flipbook, or only the first frame | `accumulateSprites` is off by default, and `indices` picks the frame. Older code passed settings by position, where the default was on. | Give the settings as an object, with `slices` and `indices`. |

`{ threshold: 0, padding: 1 }` cuts nothing at all, and saves less. Use it when the result has to match the quad pixel for pixel.

Check: with the old quad and the new geometry side by side, on the same material, you see no difference. Look at the sprite at the smallest size it is drawn at, and at the first, the last and a middle frame of every flipbook, including halfway through a fade.

## 7. Keep it that way

- Baked files are build output: bake them in the build, or commit them and run the same `diet-sprite bake` call with `--check` in CI. It fails when a file is missing or would change.
- `--preview previews/` writes a picture of every image with its geometry drawn over it. Look at them after changing an option.

Then report to the developer, per image: the technique, the vertices, and the share of the quad that is no longer drawn. Say which images you left on their quad, and why.

## Where the details are

- [API reference](https://github.com/gsimone/diet-sprite/blob/main/docs/api.md): every setting and its default.
- [Command line reference](https://github.com/gsimone/diet-sprite/blob/main/docs/cli.md): every option, the overrides file, previews, the report.
- [Using baked files in three.js](https://github.com/gsimone/diet-sprite/blob/main/docs/baked-files-in-three.md): loaders, the `.strips` mesh, blends, impostors.
- [Measurements](https://github.com/gsimone/diet-sprite/blob/main/docs/measurements.md): what each shape draws on sample images.
- [Live examples](https://gsim.one/diet-sprite/): each technique, with its settings.
