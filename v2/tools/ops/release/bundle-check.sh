#!/usr/bin/env bash
# The release's bundle without cargo (#6367): release.sh bundle as release-v2.yml runs it, on ci, so a change that
# breaks it (an import the release's install set lacks, as 0.157's zod did) fails its pull request, not a release.
# Run it after prepare.sh, which installs exactly what the release installs and writes the page folder. The programs,
# the tools and the page's WASM package are empty stand-ins: cargo builds them in the release, and their bytes are
# not what this checks. The served client is the pinned `soul` release (pin.mjs served, by gh: GH_TOKEN reads it).
#
#   bash v2/tools/ops/release/bundle-check.sh <scratch folder> <page folder>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
scratch=${1:?bundle-check.sh <scratch folder> <page folder>}
page=${2:?bundle-check.sh <scratch folder> <page folder>}
rm -rf "$scratch"
mkdir -p "$scratch/bins" "$scratch/pkg"
read -ra tools <<< "$(sed -n 's/^TOOLS=(\(.*\))$/\1/p' "$here/release.sh")"
[ ${#tools[@]} -gt 0 ] || { echo "bundle-check: no TOOLS list in release.sh" >&2; exit 1; }
for b in worldd gatewayd directoryd "${tools[@]}"; do printf '#!/bin/sh\nexit 0\n' > "$scratch/bins/$b"; done
: > "$scratch/pkg/replica.js"
: > "$scratch/pkg/replica_bg.wasm"
sha=$(git -C "$here" rev-parse HEAD)
bash "$here/release.sh" bundle "$scratch/bundle" "$sha" 0.0.0 "$scratch/bins" "$page" "$here/../../../client" "$scratch/pkg"
node -e '
  const m = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
  const want = process.argv.slice(2), have = new Set(m.artifacts.map((a) => a.name));
  const missing = want.filter((n) => !have.has(n));
  if (missing.length || !m.served.length) { console.error(`bundle-check: the manifest lacks ${missing.join(", ") || "served files"}`); process.exit(1); }
  console.log(`bundle-check: manifest.json names ${m.artifacts.length} artifacts and ${m.served.length} served files`);
' "$scratch/bundle/manifest.json" $(sed -n 's/^ARTIFACTS=(\(.*\))$/\1/p' "$here/release.sh")
