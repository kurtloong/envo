#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-dist/site}"
mkdir -p "$out/media"
cp site/index.html site/style.css site/site.js "$out/"
cp docs/media/{workspace.webp,repo-sync.webp,repo-sync-still.png,device-override.webp,device-override-still.png,conflict.webp} "$out/media/"
cp apps/desktop/src/assets/envo-mark.svg "$out/media/"
