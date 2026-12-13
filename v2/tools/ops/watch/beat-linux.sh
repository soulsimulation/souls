#!/usr/bin/env bash
# The watch's beat on real systemd (#8104), about two minutes: beat.sh install, the asking stopped and started again,
# remove. Run as root on a disposable Linux machine with systemd 254 or later, never one that runs worlds
# (.github/workflows/watch-beat-linux.yml). The units are the installed ones with shorter times and a stand-in for GitHub
# on loopback; the token is random. It passes on exactly one alert and one "back".
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "run as root on a disposable machine" >&2; exit 2; }
[ ! -e /etc/souls ] && [ ! -e /usr/local/lib/souls ] || { echo "this machine has Souls on it" >&2; exit 2; }
OPS=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
D=$(mktemp -d) U=/etc/systemd/system BEAT=/usr/local/lib/souls/watch/watch/beat.sh
trap 'kill $(jobs -p) 2> /dev/null || true' EXIT
no() { echo "FAIL $*"; cat "$D/runs" 2> /dev/null; bash "$BEAT" status || true; exit 1; }
count() { grep -c "^$1" "$D/runs" || true; }

mkdir -p /etc/souls /usr/local/lib/souls "$D/root"
bash "$OPS/install.sh" watch /usr/local/lib/souls/watch
TOKEN=$(openssl rand -hex 24) LOOK_TOKEN=$(openssl rand -hex 24)
install -m 600 /dev/null /etc/souls/watch-dispatch.token
echo "$TOKEN" > /etc/souls/watch-dispatch.token
WATCH_TOKEN=$LOOK_TOKEN node /usr/local/lib/souls/watch/watch/look.mjs --root "$D/root" --port 8091 &
# GitHub's stand-in: a `watch` run records its success with the look; any other mode is a line in runs.
cat > "$D/github.mjs" <<'JS'
import { appendFileSync } from 'node:fs';
import { createServer } from 'node:http';
createServer((req, res) => {
  let b = '';
  req.on('data', (d) => { b += d; }).on('end', async () => {
    const ok = req.headers.authorization === `Bearer ${process.env.TOKEN}`;
    const mode = ok ? JSON.parse(b).inputs.mode : 'refused';
    if (mode === 'watch') await fetch('http://127.0.0.1:8091/ops/watch', { method: 'POST', headers: { authorization: `Bearer ${process.env.LOOK_TOKEN}` } });
    appendFileSync(process.env.RUNS, `${mode} ${new Date().toISOString()}\n`);
    res.writeHead(ok ? 204 : 401).end();
  });
}).listen(8099, '127.0.0.1');
JS
TOKEN=$TOKEN LOOK_TOKEN=$LOOK_TOKEN RUNS=$D/runs node "$D/github.mjs" &
for u in ask hear; do
  mkdir -p "$U/souls-watch-$u.service.d" "$U/souls-watch-$u.timer.d"
  exec=$(sed -n 's/^ExecStart=//p' "$OPS/units/souls-watch-$u.service")
  [ "$u" = ask ] && every=5 late='' || { every=3 late=' --late-min 0.25'; }
  printf '[Unit]\nStartLimitIntervalSec=0\n[Service]\nExecStart=\nExecStart=%s --api http://127.0.0.1:8099%s\n' "$exec" "$late" > "$U/souls-watch-$u.service.d/rehearsal.conf"
  printf '[Timer]\nOnCalendar=\nOnCalendar=*:*:0/%s\n' "$every" > "$U/souls-watch-$u.timer.d/rehearsal.conf"
done
for url in "http://127.0.0.1:8091/ops/watch?last" http://127.0.0.1:8099/; do
  for _ in $(seq 30); do curl -s -o /dev/null -m 2 "$url" && continue 2; sleep 1; done
  no "nothing answers at $url after 30 s"
done
: > "$D/runs"

bash "$BEAT" install
systemd-analyze verify "$U/souls-watch-ask.service" "$U/souls-watch-ask.timer" "$U/souls-watch-hear.service" "$U/souls-watch-hear.timer"
systemctl is-enabled --quiet souls-watch-ask.timer && systemctl is-enabled --quiet souls-watch-hear.timer || no "the timers are not enabled"
sleep 25
[ "$(count watch)" -ge 5 ] || no "runs were not asked for by the timer"
[ "$(count silent)" = 0 ] || no "an alert while runs came"
bash "$BEAT" stop
sleep 40
[ "$(count silent)" = 1 ] && [ "$(count back)" = 0 ] || no "stopped: not exactly one alert"
bash "$BEAT" start
sleep 20
[ "$(count silent)" = 1 ] && [ "$(count back)" = 1 ] || no "started again: not exactly one back"
[ "$(count refused)" = 0 ] || no "the token did not reach GitHub's stand-in"
bash "$BEAT" status
[ "$(journalctl --no-pager -o cat | grep -cF "$TOKEN" || true)" = 0 ] || no "the token is in the journal"
bash "$BEAT" remove
[ -z "$(ls "$U" | grep '^souls-watch-.*\.\(service\|timer\)$')" ] || no "remove left a unit"
[ ! -e /var/lib/private/souls-watch-hear ] || no "remove left the heard state"
if systemctl is-active --quiet souls-watch-hear.timer; then no "remove left a timer running"; fi
cat "$D/runs"
echo "ok: one alert while the asking was stopped, one back when it started again, nothing left after remove"
