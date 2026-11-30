# Development

## Where things live

| Path | What |
| --- | --- |
| `rust/src/lib.rs` | The core: scanning pixels, the convex polygon, the stacked quads, the `Strips` table. Everything else calls this. |
| `rust/src/main.rs` | The `diet-sprite` command line: arguments, `.png` decoding, writing files. |
| `rust/tests/cli.rs` | Tests that run the built binary. |
| `rust/tests/properties.rs` | Tests on random sprites: every solid pixel is covered, and the geometry stays in its frame. |
| `rust/examples/measure.rs` | The measuring harness: overdraw and time for every shape on the sample images. |
| `rust/wasm/` | A second crate that wraps the core for the browser. It has no generated bindings: it exports a few functions that take numbers. |
| `packages/diet-sprite/src/` | The npm package. It reads pixels with a canvas (`imageData.ts`), calls the module (`wasm.ts`) and wraps the result for three.js. |
| `packages/diet-sprite/src/wasmModule.ts` | **Generated.** The WebAssembly module as base64 text, and a hash of the Rust sources it was built from. |
| `packages/diet-sprite/scripts/build-wasm.mjs` | Builds `rust/wasm` and writes `wasmModule.ts`. |
| `packages/diet-sprite/scripts/wasm-sources.cjs` | The list of the Rust sources of the module, and their hash. The build and the tests both use it. |
| `packages/diet-sprite/test/` | The tests of the package. `wasmModule.test.ts` checks the module itself. |
| `app/` | The demo, and the sample images in `app/assets/`. |
| `docs/` | This documentation. The figures are in `docs/images/`, with the commands that made them. |

## Set up

You need Node, [pnpm](https://pnpm.io) and a [Rust toolchain](https://rustup.rs). To build the WebAssembly module you also need its target:

```bash
pnpm install
rustup target add wasm32-unknown-unknown
```

## Build

```bash
pnpm build                              # the package, then the demo
pnpm --filter diet-sprite build         # the package only, into packages/diet-sprite/dist
pnpm dev                                # the package in watch mode, and the demo
cd rust && cargo build --release        # the command line, at rust/target/release/diet-sprite
```

`dist/index.js` is about 143 KB, 55 KB gzipped. About 117 KB of it is the WebAssembly module as base64 text: the module itself is 88 KB, 34 KB gzipped. The bundle is not minified and keeps the comments of the sources.

## The WebAssembly module

The package does not build Rust when it is built. It bundles `src/wasmModule.ts`, which is committed. After any change in `rust/src/lib.rs` or `rust/wasm/`, build it again:

```bash
pnpm --filter diet-sprite build:wasm
```

This runs `cargo build --release --target wasm32-unknown-unknown` in `rust/wasm` and writes the result into `packages/diet-sprite/src/wasmModule.ts`. Commit that file with the Rust change.

### A stale module fails the tests

If the Rust code changes and the module is not built again, the package keeps the old behaviour while the command line has the new one. A test catches it:

- `build:wasm` writes `wasmSourcesHash` in `wasmModule.ts`: a hash of the sources the module was built from.
- `packages/diet-sprite/test/wasmModule.test.ts` hashes the sources as they are and compares. `pnpm test` fails with the command to run when they differ.

The sources that are hashed are `rust/Cargo.toml`, `rust/src/lib.rs`, `rust/wasm/Cargo.toml`, `rust/wasm/Cargo.lock` and `rust/wasm/src/lib.rs`.

- **Any change counts, a comment too.** After editing a comment in one of these files, build the module again.
- `rust/src/main.rs` is not hashed: the command line is not in the module.
- The test is skipped when there is no `rust/` folder next to the package.

The same test file checks two more things: that the module has no path of the machine it was built on, and that it exports exactly the functions that `wasm.ts` calls.

### No path of your machine in the module

The messages of the panics that are compiled in the module name their source file. Without care, that is a full path with your home folder in it, published to npm. `build-wasm.mjs` gives the paths other names when it compiles:

| Path | Written as |
| --- | --- |
| Your home folder | `~` |
| `CARGO_HOME`, when it is set | `cargo` |
| The root of the repository | `.` |
| `rust/` | `diet-sprite` |
| The folder of the Rust toolchain | `rust` |

It then looks for what is left of these paths in the module, and for `/Users/`, `/home/`, `/private/`, `:\Users\`, `.cargo` and `.rustup`. **If it finds one, it stops without writing `wasmModule.ts`.**

The same sources and the same Rust toolchain now give the same module in any folder. Another version of the toolchain may not, so a diff in the base64 text alone does not prove that the module was stale: the hash does.

## Test

```bash
pnpm test                               # the package, with jest
cd rust && cargo test                   # the core, the command line and the property tests
cd rust && cargo fmt --check            # the formatting of the Rust sources
```

- The tests of the package fake the canvas and call the real WebAssembly module, in Node.
- After a change in Rust, run `cargo test`, then `build:wasm`, then `pnpm test`.
- `rust/tests/properties.rs` makes random sprites and checks, one pixel at a time, that every geometry covers its solid pixels and stays in its frame. It is the test to extend when a shape or an option is added.

## Measure

How tight the geometries are, and how long they take, is measured by a harness:

```bash
cd rust && cargo run --release --example measure -- --fast     # overdraw only, in about 2 seconds
cd rust && cargo run --release --example measure               # with the timings, in about a minute
```

Before a change to an algorithm, write what it gives now with `--dump before.tsv`. After the change, `--compare before.tsv` adds columns that tell which frames got larger, by how much, and which buffers changed. The numbers of the [measurements](measurements.md) page come from it, and that page describes its output.

The command line also has three commands that `--help` does not list:

```bash
diet-sprite bench app/assets                         # time the baking of the sample images
diet-sprite profile app/assets/impostor.png 16 16 0.5   # time each step, for a 16x16 flipbook and a threshold of 0.5
diet-sprite dump app/assets/cloud.png cloud.rgba     # write the pixels as raw RGBA, and print the size
```

`bench` takes a second argument, a file to write the baked positions and uvs to as JSON.

## Release

One workflow, `.github/workflows/ci.yml`, runs on every push and pull request. It tests and builds the library and the demo, checks the formatting of the Rust code and runs its tests, and when all of that passes it publishes the library to [pkg.pr.new](https://pkg.pr.new/~/gsimone/diet-sprite) as `0.0.0-preview-<commit>`. Nothing is published to npm. It installs with `npm install --allow-remote=all https://pkg.pr.new/gsimone/diet-sprite/diet-sprite@<commit, branch or pull request number>`: npm 12 and later refuse a package from a URL without that option, or `allow-remote=root` in the `.npmrc` of the project. The workflow needs the [pkg.pr.new GitHub App](https://github.com/apps/pkg-pr-new) on the repository. The command line tool is not published: it is built from `rust/`.

The version numbers in the repository are not the ones of what it contains. `packages/diet-sprite/package.json` says 0.0.1, which is the old version on npm: what is published from here is named after its commit instead. [Migrating from 0.0.1](migration.md) is about moving from that old version to this code. `diet-sprite --version` prints 0.0.0: the Rust crates are not published, and their version is not raised.

Changes to the package are described in `packages/diet-sprite/CHANGELOG.md`, under Unreleased.

## Documentation

The commands and the code in `docs/` and in the READMEs were run or type-checked when they were written. When behaviour changes, run them again:

- the command line examples use `app/assets/` and run from the root of the repository, in the order of their page: the `new`, `changed` and `unchanged` of an output depend on the commands before it;
- the option tables in [cli.md](cli.md) follow `diet-sprite bake --help`;
- the decoder in [strips-format.md](strips-format.md) has to agree with `diet-sprite inspect`, on files of both versions;
- the code that draws was run in a browser and compared with a full quad, pixel by pixel: the blend to the next frame of [api.md](api.md#blend-to-the-next-frame), and the mesh that plays a `.strips` file of [baked-files-in-three.md](baked-files-in-three.md#play-a-strips-file-with-one-mesh), on files of both versions, with 4, 8 and 16 bits, rectangles and trapezoids. With several frames at once, the mesh was compared with the same blend over the whole frame, and without the merge it has to cut pixels;
- the tables of [measurements.md](measurements.md) are the output of the harness;
- the figures are made by the commands in [images/README.md](images/README.md).
