// The Rust sources that the WebAssembly module of the package is built from, and a hash of them.
// The hash is written next to the module when it is built, and compared in the tests: a module
// that was not built again after a change in rust/ is found there, without Rust being needed.
const { createHash } = require("node:crypto");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");

const rust = join(__dirname, "../../../rust");

const sources = [
  "Cargo.toml",
  "src/lib.rs",
  "wasm/Cargo.toml",
  "wasm/Cargo.lock",
  "wasm/src/lib.rs",
];

function hashSources() {
  const hash = createHash("sha256");

  for (const file of sources) {
    // whatever the line endings of the checkout
    const text = readFileSync(join(rust, file), "utf8").replace(/\r\n/g, "\n");

    hash.update(`${file}\0${text}\0`);
  }

  return hash.digest("hex");
}

module.exports = { rust, sources, hashSources };
