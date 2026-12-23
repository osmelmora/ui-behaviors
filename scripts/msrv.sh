#!/bin/sh
# Checks ui-behaviors and rune-ui-behaviors on the oldest Rust each names as its rust-version,
# without --ignore-rust-version, so a dependency that asks for a newer Rust fails it too. It
# installs those toolchains through rustup the first time, and builds into target/msrv. The
# workspace's own Cargo runs each old compiler, since an older Cargo cannot read Rune's manifests,
# which it loads even for ui-behaviors alone.
set -eu
cd "$(dirname "$0")/.."
for crate in ui-behaviors rune-ui-behaviors; do
  version=$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' "$crate/Cargo.toml")
  echo "$crate on Rust $version"
  rustup toolchain install "$version" --profile minimal > /dev/null 2>&1
  RUSTC=$(rustup which --toolchain "$version" rustc) \
    cargo check -q -p "$crate" --target-dir target/msrv
done
