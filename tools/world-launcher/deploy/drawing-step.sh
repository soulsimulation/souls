#!/usr/bin/env bash
# The release's drawing-browser step (#7931), run by release.sh after the launcher's dependencies are installed:
#   tools/world-launcher/deploy/drawing-step.sh <ssh target> <release dir> <releases root> <build> <stage>
# On the host, as root: the browsers path and the user are the launcher's own, read from its unit
# (sim-worlds@<stage>: its environment files, which win, then its Environment=; /opt/pw-browsers and simworlds when it
# sets none), so the step installs where the launcher looks and checks as the launcher would draw. The launcher's pinned
# Playwright installs its Chromium there, idempotently: an installed revision is kept. Then that user, with that path,
# must be able to draw (drawing-browser.mjs: Chromium starts headless, a page has WebGL). Only when it cannot are the
# system libraries installed (--with-deps), with apt waiting up to 5 minutes for a lock another apt holds (unattended
# upgrades took it in 0.180's release): Playwright runs apt-get as root with this environment, so APT_CONFIG reaches it.
# Then it checks again.
# Covers are not worth stopping a release: when either fails, the log's tail and a loud warning (in the release log
# and, under GitHub Actions, its summary) say that world covers and place shots will not draw, and why; this exits 0
# and the release goes on to its activation. SHIP_SSH names another ssh (tests).
set -uo pipefail
HOST="$1"; REL="$2"; RELROOT="$3"; BUILD="$4"; STAGE="$5"; SSH="${SHIP_SSH:-ssh}"
echo "== the drawing browser (Playwright's Chromium for world covers and place shots)"
OUT="$($SSH "$HOST" "cd $REL/tools/world-launcher || { echo 'draw-fail: the release has no tools/world-launcher'; exit 0; }
  unit=sim-worlds@$STAGE; set_in() { [ \$# -gt 0 ] || return 0; sed -n 's/^[[:space:]]*PLAYWRIGHT_BROWSERS_PATH=[\"'\'']\\{0,1\\}\\([^\"'\'']*\\).*/\\1/p' \"\$@\" 2>/dev/null | tail -1; }
  browsers=\$(set_in \$(systemctl show -p EnvironmentFiles --value \$unit | awk '{print \$1}'))
  [ -n \"\$browsers\" ] || browsers=\$(systemctl show -p Environment --value \$unit | tr ' ' '\\n' | set_in /dev/stdin)
  [ -n \"\$browsers\" ] || browsers=/opt/pw-browsers
  user=\$(systemctl show -p User --value \$unit); [ -n \"\$user\" ] || user=simworlds
  echo \"   the launcher's unit environment: browsers in \$browsers, drawing as \$user\"
  export PLAYWRIGHT_BROWSERS_PATH=\"\$browsers\"
  draw() { sudo -u \"\$user\" -H env PLAYWRIGHT_BROWSERS_PATH=\"\$browsers\" node $REL/tools/world-launcher/drawing-browser.mjs 2>&1; }
  if ! nice -n 10 ./node_modules/.bin/playwright install chromium > $RELROOT/$BUILD.browser.log 2>&1; then
    tail -20 $RELROOT/$BUILD.browser.log; echo 'draw-fail: the drawing browser did not install (playwright install chromium)'; exit 0
  fi
  if SAID=\$(draw); then echo \"\$SAID\"; exit 0; fi
  printf 'DPkg::Lock::Timeout \"300\";\n' > $RELROOT/$BUILD.apt.conf
  if ! APT_CONFIG=$RELROOT/$BUILD.apt.conf nice -n 10 ./node_modules/.bin/playwright install --with-deps chromium >> $RELROOT/$BUILD.browser.log 2>&1; then
    tail -20 $RELROOT/$BUILD.browser.log; echo 'draw-fail: the drawing browser did not install (playwright install --with-deps chromium)'; exit 0
  fi
  draw || echo 'draw-fail: the launcher cannot draw here (drawing-browser.mjs)'" 2>&1)" || OUT="$OUT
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
