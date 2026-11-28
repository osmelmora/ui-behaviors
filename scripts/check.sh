#!/bin/sh
# Every check a change must pass, run locally as `mise run check` and by CI's test job.
set -eu
cd "$(dirname "$0")/.."
scripts/lint.sh
cargo clippy -q --workspace --all-targets -- -D warnings
# The gallery's window draws with Rune's Metal backend, which builds on macOS only.
if [ "$(uname)" = Darwin ]; then
  cargo clippy -q -p gallery --features window --all-targets -- -D warnings
fi
cargo test -q --workspace
# Every public item of both crates has a doc comment: the doc gate denies a missing one.
RUSTDOCFLAGS="-D warnings -D missing_docs" cargo doc -q --no-deps -p ui-behaviors -p rune-ui-behaviors
scripts/msrv.sh
# An app in a workspace of its own, set up as the README says.
scripts/consumer.sh
