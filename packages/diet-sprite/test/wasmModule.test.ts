import { existsSync } from "fs";
import { wasmBase64, wasmSourcesHash } from "../src/wasmModule";

// what the script that builds the module uses, so that the two can't disagree
const { rust, hashSources } = require("../scripts/wasm-sources.cjs");

describe("the WebAssembly module", () => {
  const bytes = Buffer.from(wasmBase64, "base64");

  // the package can be tested without the Rust sources next to it
  (existsSync(rust) ? it : it.skip)(
    "was built from the Rust sources as they are",
    () => {
      if (wasmSourcesHash !== hashSources()) {
        throw new Error(
          "src/wasmModule.ts is not the module of the sources in rust/: they changed since it was " +
            "built. Build it again with `pnpm --filter diet-sprite build:wasm`."
        );
      }
    }
  );

  it("has no path of the machine it was built on", () => {
    const text = bytes.toString("latin1");

    for (const path of [
      "/Users/",
      "/home/",
      "/private/",
      ":\\Users\\",
      ".cargo",
      ".rustup",
    ]) {
      expect(text.includes(path)).toBe(false);
    }

    // the sources it names are the ones of the crate and of the Rust library
    const sources = text.match(/[\w~./\\-]+\.rs/g) ?? [];

    expect(sources.length).toBeGreaterThan(0);

    for (const source of sources) {
      expect(source).toMatch(/^(diet-sprite\/|src\/|rust\/|\/rustc?\/)/);
    }
  });

  it("has the functions that the package calls, and no others", () => {
    const { exports } = new WebAssembly.Instance(
      new WebAssembly.Module(bytes),
      {}
    );
    const functions = Object.keys(exports).filter(
      (name) => typeof exports[name] === "function"
    );

    expect(functions.sort()).toEqual(
      [
        "add_pixels",
        "area_reduction",
        "bake",
        "begin",
        "cuts",
        "index_count",
        "indices",
        "input",
        "keep",
        "positions",
        "shared_cuts",
        "solid_rows_end",
        "solid_rows_start",
        "uvs",
      ].sort()
    );
  });
});
