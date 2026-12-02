+++
title "Installation"
description "Build the sagys binary from source."
weight 1
+++

sagys is a single binary with no runtime dependencies: grammars, themes and the Sass compiler are
built in. It is not published on crates.io yet, so install it from its repository with a recent
stable Rust toolchain (Rust 1.88 or newer):

```sh
git clone https://github.com/metta-systems/sagys
cd sagys
cargo install --path .
```

This puts `sagys` into `~/.cargo/bin`. Check that it is on your `PATH`:

```sh
which sagys
```

## Updating

Pull the repository and run `cargo install --path .` again.

## Next

Continue with the [quick start](quick-start.md).
