# TinyASR, vendored

- Upstream: https://github.com/dkaraush/tinyasr
- Commit: `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`
- License: Apache-2.0 (`LICENSE`, copied unchanged; upstream has no `NOTICE`)

## Why it is vendored

- The crates.io package `tinyasr` 0.1.0 is labeled GPL-3.0-or-later. Never
  depend on it.
- The upstream repository carries about 1.36 GB of model weights, which every
  Cargo git checkout would download.

## What is here

`src/` and `LICENSE` are upstream's files, byte for byte. Model weights, the web
demo, the C headers, and the README are left out.

## Local changes

- `Cargo.toml` is Hex's: `rlib` only (upstream also builds a `staticlib`), no
  `[profile.release]` (Cargo ignores one outside the workspace root), and
  `dead_code` allowed.
- `rustfmt.toml` turns formatting off, because `cargo fmt --all` also visits path
  dependencies.
- `.gitattributes` turns line-ending conversion off.

No source file is modified.

## Updating

```sh
git clone --filter=blob:none --no-checkout https://github.com/dkaraush/tinyasr
git -C tinyasr -c core.autocrlf=false archive <commit> src LICENSE | tar -x -C vendor/tinyasr
cargo test --release --manifest-path vendor/tinyasr/Cargo.toml
```

Then update the commit here and in `THIRD_PARTY_NOTICES.md`.
