#!/bin/sh
# Each crate carries the root LICENSE, so the licence travels with a packaged or copied crate.
# `scripts/license.sh` checks the copies, and `scripts/license.sh --fix` copies the root over them.
set -eu
cd "$(dirname "$0")/.."
for crate in ui-behaviors rune-ui-behaviors; do
  if [ "${1-}" = --fix ]; then
    cp LICENSE "$crate/"
  elif ! cmp -s LICENSE "$crate/LICENSE"; then
    echo "$crate: LICENSE differs from the root copy (scripts/license.sh --fix)"
    exit 1
  fi
done
