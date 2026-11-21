#!/usr/bin/env bash
# Captures the gallery's stills and videos into gallery/media, headless. Needs ffmpeg on PATH
# for the videos. Run it from anywhere: ./gallery/capture.sh
set -euo pipefail

cd "$(dirname "$0")/.."
media=gallery/media
mkdir -p "$media"

cargo build -p gallery --features window --bin gallery --example video_script
bin=target/debug/gallery
script=target/debug/examples/video_script
scripts=$(mktemp -d)
trap 'rm -rf "$scripts"' EXIT

# One still per story: the stage alone, at a moment its script has reached (seconds from the
# story opening), so popups show open.
still() {
  local story=$1 at=$2 slug=$3
  "$bin" --playground "$story" --at "$at" --snap "$media/$slug.png" > /dev/null
  echo "$media/$slug.png"
}

still "Navigation/Tabs" 2.4 navigation-tabs
still "Inputs/Slider" 2.4 inputs-slider
still "Inputs/Combobox" 1.6 inputs-combobox
still "Inputs/Select" 2.2 inputs-select
still "Lists/Native listbox" 2.4 lists-native-listbox
still "Lists/Virtual listbox" 2.4 lists-virtual-listbox
still "Lists/Tree" 7.0 lists-tree
still "Menus/Menu button" 4.5 menus-menu-button
still "Menus/Context menu" 3.0 menus-context-menu
still "Overlays/Dialog" 1.8 overlays-dialog
still "Overlays/Popover" 2.4 overlays-popover
still "Overlays/Tooltip" 1.0 overlays-tooltip

# A video is the whole window with keycaps. Its script sends the variant's keys as real
# input, so every keycap is a key that reached the stage. In such a run the story's R
# trigger only focuses where the script starts.
video() {
  local story=$1 variant=$2 slug=$3
  "$script" "$story" "$variant" > "$scripts/$slug.json"
  "$bin" --playground "$story" --variant "$variant" --script "$scripts/$slug.json" \
    --video "$media/$slug.mp4" --keys --scale 1.5 --fps 30 > /dev/null
  echo "$media/$slug.mp4"
}

video "Lists/Tree" "Single" tree-walk
video "Inputs/Combobox" "Strict" combobox-filter
video "Menus/Menu button" "Left to right" menu-submenu
video "Inputs/Slider" "Volume" slider-keys
video "Overlays/Dialog" "Alert dialog" dialog-focus

du -ch "$media"/* | tail -1
