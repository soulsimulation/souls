#!/bin/bash
# The full test suite off the laptop, on a Modal CPU container (lane OPS2; doc: tools/test-harness/REMOTE-SUITE.md).
#   tools/test-harness/remote-suite.sh <outDir> [--ref HEAD] [--baseline-ref main|none] [--skip V7,V8] [--node 22]
# Ships `git archive <ref>` (committed tree only) plus the baseline ref, runs one-validation.sh remotely with V7 (real
# Chrome, needs a GPU) and V8 (laptop production histories) skipped by default, and unpacks the logs into
# <outDir>/out/suite (SUMMARY.tsv there). Needs `modal` installed and authenticated:
# MODAL_TOKEN_ID/MODAL_TOKEN_SECRET in the environment (CI), or a Modal profile (MODAL_PROFILE picks one).
# Nothing runs on the laptop but git archive and the Modal client: no ports, no node test processes.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="${1:?usage: remote-suite.sh <outDir> [--ref HEAD] [--baseline-ref main|none] [--skip V7,V8] [--node 22]}"; shift
REF=HEAD; BASE=main; SKIP=V7,V8; NODE=22; SERVER_FILES=""; HARNESS=HEAD; ONLY=
while [ $# -gt 0 ]; do case "$1" in --ref) REF="$2"; shift;; --baseline-ref) BASE="$2"; shift;; --skip) SKIP="$2"; shift;;
  --node) NODE="$2"; shift;; --server-files) SERVER_FILES="$2"; shift;; --harness-ref) HARNESS="$2"; shift;;
  --only) ONLY="$2"; shift;; *) echo "unknown arg $1"; exit 2;; esac; shift; done
# --only V1-types,V4-web,…: a scoped candidate run (release-gate.sh --scope auto) of exactly these contract steps
command -v modal >/dev/null || { echo "modal CLI not found: pip install modal && modal token new"; exit 2; }
# Current Modal clients refuse image builder 2023.12, the workspace default, so the gate image is built with 2025.06
export MODAL_IMAGE_BUILDER_VERSION="${MODAL_IMAGE_BUILDER_VERSION:-2025.06}"
[ -z "$(git -C "$ROOT" status --porcelain --untracked-files=no)" ] || echo "note: uncommitted changes are NOT shipped (git archive $REF)"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
STAGE="$(mktemp -d "$OUT/.stage.XXXXXX")"
# Preserve gate inputs on success and failure; never delete the local archive stage.
retain_stage() {
  local original_exit=$? destination=""
  if [ -d "$STAGE" ]; then
    if mkdir -p "$HOME/.Trash" && destination="$(mktemp -d "$HOME/.Trash/sim-gate-stage.XXXXXX")" && mv "$STAGE" "$destination/"; then
      printf 'retained local gate stage in %s\n' "$destination" >&2
    else
      printf 'local gate stage retention move failed; retained paths: %s %s\n' "$STAGE" "$destination" >&2
    fi
  fi
  return "$original_exit"
}
trap retain_stage EXIT
REF="$(git -C "$ROOT" rev-parse --verify "$REF^{commit}")"
HARNESS="$(git -C "$ROOT" rev-parse --verify "$HARNESS^{commit}")"
[ "$BASE" = none ] || BASE="$(git -C "$ROOT" rev-parse --verify "$BASE^{commit}")"
git -C "$ROOT" archive --format=tar.gz -o "$STAGE/head.tgz" "$REF"
git -C "$ROOT" archive --format=tar.gz -o "$STAGE/harness.tgz" "$HARNESS" tools/test-harness
# The source ref's lockfile keys modal_suite.py's prebuilt dependency layer (pnpm fetch, cached by Modal per content).
mkdir -p "$STAGE/deps"
git -C "$ROOT" show "$REF:pnpm-lock.yaml" > "$STAGE/deps/pnpm-lock.yaml"
git -C "$ROOT" show "$REF:pnpm-workspace.yaml" > "$STAGE/deps/pnpm-workspace.yaml"
# Media (tools/assets, not in git): the source ref's manifest and puller key modal_suite.py's cached asset layer, and every
# extracted tree pulls its own manifest from that cache before the suite. Refs without a manifest carry their media in git.
# pull.mjs keeps its repository-relative path so its own relative import (../lib/is-main.mjs, since #4161) resolves.
if git -C "$ROOT" cat-file -e "$REF:tools/assets/manifest.json" 2>/dev/null; then
  mkdir -p "$STAGE/assets/tools/assets" "$STAGE/assets/tools/lib"
  git -C "$ROOT" show "$REF:tools/assets/manifest.json" > "$STAGE/assets/manifest.json"
  git -C "$ROOT" show "$REF:tools/assets/pull.mjs" > "$STAGE/assets/tools/assets/pull.mjs"
  if git -C "$ROOT" cat-file -e "$REF:tools/lib/is-main.mjs" 2>/dev/null; then
    git -C "$ROOT" show "$REF:tools/lib/is-main.mjs" > "$STAGE/assets/tools/lib/is-main.mjs"
  fi
fi
# Z3: the gitignored inputs of the full campus re-extraction (V3-mars-engine, CAMPUS_FULL=1), as the exact bytes the
# harness pins in campus-assets.json; one-validation.sh copies them into each tree. Missing or different bytes stop here.
if CAMPUS_PINS="$(git -C "$ROOT" show "$HARNESS:tools/test-harness/campus-assets.json" 2>/dev/null)"; then
  mkdir -p "$STAGE/campus"; printf '%s\n' "$CAMPUS_PINS" > "$STAGE/campus/campus-assets.json"
  node --input-type=module - "$STAGE/campus" <<'JS' || { echo "campus assets: missing or not the pinned bytes (tools/test-harness/campus-assets.json; CAMPUS_ASSETS_SRC overrides the source dir)"; exit 2; }
import { createHash } from 'node:crypto'; import { constants, copyFileSync, readFileSync } from 'node:fs'; import { join } from 'node:path';
const dir = process.argv[2], pins = JSON.parse(readFileSync(join(dir, 'campus-assets.json'), 'utf8')), src = process.env.CAMPUS_ASSETS_SRC || pins.source;
for (const [name, f] of Object.entries(pins.files)) {
  copyFileSync(join(src, name), join(dir, name), constants.COPYFILE_FICLONE);
  const bytes = readFileSync(join(dir, name)), sha = createHash('sha256').update(bytes).digest('hex');
  if (bytes.length !== f.bytes || sha !== f.sha256) throw Error(`${name}: ${bytes.length} bytes, sha256 ${sha}`);
}
JS
fi
(cd "$ROOT" && node tools/test-harness/historical-inputs.mjs "$REF" "$STAGE/historical-inputs.pack")
# #2213: the archive carries no tags, so the latest release tag's client SOURCES.json goes beside it (soul-stamp.test.mjs
# reads it through SOUL_RELEASE_SOURCES, set by one-validation.sh) to check that a changed frozen file moved its version.
if TAG="$(git -C "$ROOT" describe --tags --match 'v*' --abbrev=0 "$REF" 2>/dev/null)" &&
   SOURCES="$(git -C "$ROOT" show "$TAG:tools/world-launcher/soul/SOURCES.json" 2>/dev/null)"; then
  printf '%s' "$SOURCES" | node -e 'let s="";process.stdin.on("data",c=>s+=c).on("end",()=>process.stdout.write(JSON.stringify({tag:process.argv[1],sources:JSON.parse(s)})+"\n"))' "$TAG" > "$STAGE/release-sources.json"
fi
{ echo "head $REF $(git -C "$ROOT" rev-parse "$REF")"; } > "$STAGE/REFS.txt"
if [ "$BASE" != none ]; then git -C "$ROOT" archive --format=tar.gz -o "$STAGE/base.tgz" "$BASE"; echo "baseline $BASE $(git -C "$ROOT" rev-parse "$BASE")" >> "$STAGE/REFS.txt"; fi
node --input-type=module - "$STAGE" "$REF" "$BASE" "$HARNESS" "$(git -C "$ROOT" rev-parse "$HARNESS:tools/test-harness")" "$NODE" "$SKIP" "$SERVER_FILES" "$ONLY" <<'JS'
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
const [stage,sourceSha,base,harnessRef,harnessTree,node,skip,files,only] = process.argv.slice(2);
const hash = p => createHash('sha256').update(readFileSync(`${stage}/${p}`)).digest('hex');
writeFileSync(`${stage}/RUN-METADATA.json`, JSON.stringify({schemaVersion:1,sourceSha,baselineSha:base==='none'?null:base,harnessRef,harnessTree,harnessArchiveSha256:hash('harness.tgz'),sourceArchiveSha256:hash('head.tgz'),node,skip:skip.split(',').filter(Boolean),serverFiles:files.split(/\s+/).filter(Boolean),...(only?{only:only.split(',')}:{}),suiteCompleted:false}, null, 2)+'\n');
JS
cat "$STAGE/REFS.txt"; mkdir -p "$OUT"; cp "$STAGE/REFS.txt" "$OUT/"
git -C "$ROOT" show "$HARNESS:tools/test-harness/modal_suite.py" > "$STAGE/modal_suite.py"
REMOTE_SUITE_SRC="$STAGE" REMOTE_SUITE_NODE="$NODE" modal run "$STAGE/modal_suite.py" --out "$OUT" --skip "$SKIP" --server-files "$SERVER_FILES" --only "$ONLY" 2>&1 | tee "$OUT/modal.log"
[ -f "$OUT/out/suite/SUMMARY.tsv" ] && column -t -s $'\t' "$OUT/out/suite/SUMMARY.tsv"
