#!/bin/sh
# Builds the gallery for the web into out/gallery-web with Rune's own scripts/web-build.sh, from
# the Rune checkout Cargo fetched at the pinned rev. Arguments go to web-build.sh, such as --dev
# or --opt.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/out/gallery-web"
rune=$(cargo metadata -q --format-version 1 --manifest-path "$root/Cargo.toml" | python3 -c '
import json, os, sys
packages = json.load(sys.stdin)["packages"]
rune = next(p for p in packages if p["name"] == "rune" and (p["source"] or "").startswith("git+"))
print(os.path.dirname(os.path.dirname(os.path.dirname(rune["manifest_path"]))))
')
mkdir -p "$out"
cp "$root/gallery/web/index.html" "$out/index.html"
cd "$root"
"$rune/scripts/web-build.sh" gallery --out "$out" --no-html "$@"
