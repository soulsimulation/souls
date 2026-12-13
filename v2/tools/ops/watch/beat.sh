#!/usr/bin/env bash
# The watch timer on the world machine (#8104): install it, stop it, take it away. Runbook: v2/docs/runbook/alerts.md,
# "The beat". Each release puts this file in /usr/local/lib/souls/watch/watch; run it there, as root:
#
#   bash beat.sh install   lays the two services and their timers, asks GitHub for one run, and only when GitHub
#                          accepts it enables and starts both timers. Run again, it lays the same again (after a
#                          release that changes a unit, or once the webhook's file exists).
#   bash beat.sh stop      stops asking for runs. The other timer still hears, so the silence is told after 15 minutes.
#   bash beat.sh start     asks again.
#   bash beat.sh remove    stops and removes everything install laid, and the heard state. The token's file stays.
#   bash beat.sh status    the timers, the last lines of both services.
#
# WATCH_TOKEN_FILE (/etc/souls/watch-dispatch.token) is the file with the GitHub token, which no other account may read;
# WATCH_WEBHOOK_FILE (/etc/souls/watch-webhook), when it exists, one line with the Discord channel's webhook: the
# message then goes there straight from this machine, else through watch.yml. Neither file is ever read here, copied or
# printed: systemd hands them to the services. Tests set BEAT_UNITS and BEAT_LOOK.
set -euo pipefail
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
UNITS=${BEAT_UNITS:-/etc/systemd/system}
LOOK=${BEAT_LOOK:-http://127.0.0.1:8091/ops/watch?last}
TOKEN_FILE=${WATCH_TOKEN_FILE:-/etc/souls/watch-dispatch.token}
WEBHOOK_FILE=${WATCH_WEBHOOK_FILE:-/etc/souls/watch-webhook}

refuse() {
  echo "refused: $*" >&2
  exit 3
}
root() { [ -n "${BEAT_UNITS:-}" ] || [ "$(id -u)" = 0 ] || refuse "beat.not-root: run it as root"; }
private() { # <file>: one that only its owner can read
  [[ $1 =~ ^/[A-Za-z0-9._/-]+$ ]] || refuse "beat.path: $1 is not a plain absolute path"
  [ -f "$1" ] || refuse "beat.no-file: there is no $1"
  [ "$(ls -ldL -- "$1" | cut -c5-10)" = '------' ] || refuse "beat.open-file: $1 can be read by others (chmod 600)"
}
remove() {
  systemctl disable --now souls-watch-ask.timer souls-watch-hear.timer 2> /dev/null || true
  systemctl stop souls-watch-ask.service souls-watch-hear.service 2> /dev/null || true
  systemctl clean --what=state souls-watch-hear.service 2> /dev/null || true
  rm -f "${UNITS:?}/souls-watch-ask.service" "${UNITS:?}/souls-watch-ask.timer" \
    "${UNITS:?}/souls-watch-hear.service" "${UNITS:?}/souls-watch-hear.timer" \
    "${UNITS:?}/souls-watch-hear.service.d/10-webhook.conf"
  rmdir "${UNITS:?}/souls-watch-hear.service.d" 2> /dev/null || true
  systemctl daemon-reload
}

case "${1:-}" in
  install)
    root
    private "$TOKEN_FILE"
    if [ -e "$WEBHOOK_FILE" ]; then private "$WEBHOOK_FILE"; fi
    # A look from before #8104 cannot keep the time, so every run would be told as missing.
    [[ $(curl -fsS -m 10 "$LOOK" 2> /dev/null || true) == *'"last_success_ms"'* ]] ||
      refuse "beat.look: the look does not give the watch's last success; move the machine to a release that has #8104 first"
    for u in souls-watch-ask souls-watch-hear; do
      sed "s|@@TOKEN_FILE@@|$TOKEN_FILE|" "$HERE/../units/$u.service" > "$UNITS/$u.service"
      cp "$HERE/../units/$u.timer" "$UNITS/$u.timer"
      chmod 644 "$UNITS/$u.service" "$UNITS/$u.timer"
    done
    if [ -e "$WEBHOOK_FILE" ]; then
      mkdir -p "$UNITS/souls-watch-hear.service.d"
      printf '[Service]\nLoadCredential=webhook:%s\nEnvironment=DISCORD_WEBHOOK_FILE=%%d/webhook BEAT_SINK=discord-webhook\n' \
        "$WEBHOOK_FILE" > "$UNITS/souls-watch-hear.service.d/10-webhook.conf"
      channel="straight to the Discord channel"
    else
      rm -f "${UNITS:?}/souls-watch-hear.service.d/10-webhook.conf"
      channel="through watch.yml (there is no $WEBHOOK_FILE), so not while GitHub starts no runs"
    fi
    systemctl daemon-reload
    if ! systemctl start souls-watch-ask.service; then
      journalctl -u souls-watch-ask.service -n 5 --no-pager -o cat || true
      remove
      refuse "beat.ask: GitHub did not accept the first run; everything laid is removed again"
    fi
    systemctl enable --now souls-watch-ask.timer souls-watch-hear.timer
    echo "installed: a watch run is asked for every 5 minutes; its silence is told after 15 minutes, $channel"
    ;;
  stop)
    root
    systemctl stop souls-watch-ask.timer
    echo "stopped: no run is asked for until start (or a reboot); the silence is told after 15 minutes"
    ;;
  start)
    root
    systemctl start souls-watch-ask.timer
    echo "started: the next run is asked for within 5 minutes"
    ;;
  remove)
    root
    remove
    echo "removed: the timers, their services and the heard state; $TOKEN_FILE stays"
    ;;
  status)
    systemctl list-timers --all --no-pager souls-watch-ask.timer souls-watch-hear.timer
    for u in souls-watch-ask souls-watch-hear; do journalctl -u "$u.service" -n 5 --no-pager -o short-iso || true; done
    ;;
  *)
    echo "install | stop | start | remove | status (see the top of $0)" >&2
    exit 2
    ;;
esac
