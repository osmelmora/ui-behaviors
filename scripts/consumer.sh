#!/bin/sh
# Builds and tests examples/consumer, an app in a workspace of its own that builds on
# rune-ui-behaviors as the README says. It resolves on its own, with its own lock and patches, and
# builds into the workspace's target directory, so that a warm run builds little.
set -eu
cd "$(dirname "$0")/.."
manifest=examples/consumer/Cargo.toml
# The workspace's dev profile from its Cargo.toml, which a workspace of its own doesn't read. With
# its own, full debug info, the app would reuse none of the dependencies the workspace built. The
# flags go after the subcommand: Clippy ignores a `--config` given before `clippy`.
cargo_workspace_profile() {
  command=$1
  shift
  cargo "$command" --config 'profile.dev.debug="line-tables-only"' \
    --config 'profile.dev.package."*".debug=false' "$@"
}
cargo fmt --check --manifest-path "$manifest"
cargo_workspace_profile clippy -q --all-targets --manifest-path "$manifest" --target-dir target \
  -- -D warnings
cargo_workspace_profile test -q --manifest-path "$manifest" --target-dir target
