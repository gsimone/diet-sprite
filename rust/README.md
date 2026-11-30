# diet-sprite, the Rust crate

The core of `diet-sprite`, and its command line tool. It makes tight geometry around the solid pixels of sprites and flipbooks, so the GPU draws fewer transparent pixels.

| | |
| --- | --- |
| `src/lib.rs` | The library, `diet_sprite_bake`: scanning pixels, the convex polygon, the stacked quads, the `.strips` table. |
| `src/main.rs` | The `diet-sprite` binary. |
| `wasm/` | A crate that wraps the library for the browser. The npm package carries its build. |
| `tests/` | `cli.rs` runs the binary. `properties.rs` checks every shape on random sprites. |
| `examples/measure.rs` | The measuring harness behind the [measurements](../docs/measurements.md). |

The crates are not published. Build them from this folder.

## The command line

```bash
cargo install --path .
```

or, without installing, `cargo build --release` and run `target/release/diet-sprite`.

Bake every `.png` of a folder to a `.json` file with positions, uvs and triangle indices:

```bash
diet-sprite bake ../app/assets/ --out baked/
```

Bake every frame of a 16×16 flipbook:

```bash
diet-sprite bake ../app/assets/impostor.png --slices 16x16 --out baked/
```

Bake the same flipbook to a small binary table, and print it:

```bash
diet-sprite bake ../app/assets/impostor.png --slices 16x16 --format strips --out baked/
diet-sprite inspect baked/impostor.strips
```

Look at what a bake gives, without a browser. This writes `previews/impostor.preview.png`:

```bash
diet-sprite bake ../app/assets/impostor.png --slices 16x16 --out baked/ --preview previews/
```

Fail a build when a baked file is not up to date. The same call with `--check` writes nothing, and exits with status 1 when it would have written something:

```bash
diet-sprite bake ../app/assets/impostor.png --slices 16x16 --out baked/ --check
```

`diet-sprite bake -h` lists the options, and `diet-sprite bake --help` describes each of them. The exit status is 0 when every image was baked, 1 when some could not be or when `--check` finds a file to write, 2 when the call is wrong.

- [Command line reference](../docs/cli.md): every option, options per image, previews, recipes, the `--json` report.
- [`.json` format](../docs/json-format.md) and [`.strips` format](../docs/strips-format.md): what the files contain.
- [Using baked files in three.js](../docs/baked-files-in-three.md).

## The library

The library has no dependencies when built without the `cli` feature. A program that reads `.strips` files can use it for that:

```toml
[dependencies]
diet-sprite-bake = { path = "path/to/diet-sprite/rust", default-features = false }
```

```rust
use diet_sprite_bake::Strips;

fn main() -> Result<(), String> {
    let bytes = std::fs::read("baked/impostor.strips").map_err(|e| e.to_string())?;
    // reads both versions of the format, DSQ1 and DSQ2
    let strips = Strips::from_bytes(&bytes)?;

    println!(
        "version {}: {} frames of {} strips, {} values per strip",
        strips.version, strips.frames, strips.strips, strips.values
    );

    // the sides of a strip of a frame, as fractions of the width of the frame:
    // left and right on its top row, then left and right on its bottom row.
    // The two pairs are the same when the strip has 2 values
    let (frame, strip) = (0, 1);
    let [left_top, right_top, left_bottom, right_bottom] = strips.sides(frame, strip);

    // the rows of the frame that the strip covers
    let (top, bottom) = (strips.limit(strip), strips.limit(strip + 1));

    println!(
        "frame {frame}, strip {strip}: rows {top} to {bottom}, \
         from {left_top} to {right_top} at the top, {left_bottom} to {right_bottom} at the bottom"
    );

    Ok(())
}
```

- Use `sides` and not `edges` directly: a strip has `values` numbers in `edges`, 2 or 4, so its index there is not always `strip * 2`.
- `strips.cuts` has the row where each strip starts, then the row where the last one ends, for both versions.
- `Strips::new` makes the table of the first version from the rows of the frames, and `Strips::with_cuts` the second, on cuts from `get_shared_cuts` or `Strips::grid_cuts`. Both return a `Result`: a number that does not fit in the 16 bits of the header is an error.

To bake from Rust, `bake` takes the pixels of a sprite and returns a `Geometry` with `positions`, `uv`, `index` and `area_reduction`. `bake_extents` does the same from rows that were already scanned, and `get_shared_cuts`, `get_quads_at` and `bake_quads` make the quads of the frames of a flipbook on the same rows. The top of `src/lib.rs` lists the steps.

## Tests

```bash
cargo test
cargo fmt --check
```

To measure what a change does to the geometries, see the harness in [development](../docs/development.md#measure):

```bash
cargo run --release --example measure -- --fast
```

After a change in `src/lib.rs` or `wasm/`, the WebAssembly module of the npm package has to be built again. See [development](../docs/development.md).
