_default:
  @just --list

format:
  cargo fmt --all

test:
  cargo test

docs:
  cd doc/manual && cargo run -- dev
