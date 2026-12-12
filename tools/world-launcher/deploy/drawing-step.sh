#!/usr/bin/env bash
# The release's drawing-browser step (#7931), run by release.sh after the launcher's dependencies are installed:
#   tools/world-launcher/deploy/drawing-step.sh <ssh target> <release dir> <releases root> <build>
# On the host, as root: the launcher's pinned Playwright installs its Chromium and the system libraries it needs into
# /opt/pw-browsers (where platform.mjs browsersPath looks), idempotently: an installed revision is kept. Then the
# launcher's user must be able to draw (drawing-browser.mjs: Chromium starts headless, a page has WebGL).
# Covers are not worth stopping a release: when either fails, the log's tail and a loud warning (in the release log
# and, under GitHub Actions, its summary) say that world covers and place shots will not draw, and why; this exits 0
# and the release goes on to its activation. SHIP_SSH names another ssh (tests).
set -uo pipefail
HOST="$1"; REL="$2"; RELROOT="$3"; BUILD="$4"; SSH="${SHIP_SSH:-ssh}"
echo "== the drawing browser (Playwright's Chromium for world covers and place shots)"
OUT="$($SSH "$HOST" "cd $REL/tools/world-launcher || { echo 'draw-fail: the release has no tools/world-launcher'; exit 0; }
  if ! PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers nice -n 10 ./node_modules/.bin/playwright install --with-deps chromium > $RELROOT/$BUILD.browser.log 2>&1; then
    tail -20 $RELROOT/$BUILD.browser.log; echo 'draw-fail: the drawing browser did not install (playwright install --with-deps chromium)'; exit 0
  fi
  sudo -u simworlds -H env PLAYWRIGHT_BROWSERS_PATH=/opt/pw-browsers node $REL/tools/world-launcher/drawing-browser.mjs 2>&1 || echo 'draw-fail: the launcher cannot draw here (drawing-browser.mjs)'" 2>&1)" || OUT="$OUT
draw-fail: the step did not run on the host (ssh exit $?)"
printf '%s\n' "$OUT" | grep -v '^draw-fail: '
WHY="$(printf '%s\n' "$OUT" | sed -n 's/^draw-fail: //p' | head -1)"
if [ -n "$WHY" ]; then
  # the check's own reason, when it gave one ({"ok":false,"why":"..."})
  SAID="$(printf '%s\n' "$OUT" | sed -n 's/^{"ok":false,"why":"\(.*\)"}$/\1/p' | head -1)"
  LINE="world covers and place shots will not draw: $WHY${SAID:+: $SAID}"
  echo "::warning title=World covers::$LINE"
  [ -z "${GITHUB_STEP_SUMMARY:-}" ] || printf '> [!WARNING]\n> %s\n' "$LINE" >> "$GITHUB_STEP_SUMMARY"
else
  echo "   the launcher can draw world covers and place shots"
fi
exit 0
