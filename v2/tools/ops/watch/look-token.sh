#!/usr/bin/env bash
# The look's token for one run of the watcher's workflow (#5640), so the owner sets no secret by hand.
#
# The token is WATCH_TOKEN in the production host's /etc/souls/watch.env, the file souls-watch-look.service reads.
# The repository secret WATCH_TOKEN, when set, wins and the host is not asked. Else, with the deploy key of the
# `production` environment (DEPLOY_SSH_KEY, SIM_DEPLOY_KNOWN_HOSTS, SIM_DEPLOY_HOST, SIM_DEPLOY_USER, as
# offsite-backup.yml's rhost), one ssh call reads that one line of that one file as root and prints nothing else. The
# value is masked (`::add-mask::`) before anything else and handed to the later steps only through $GITHUB_ENV; it
# is never printed, and neither is the host. With no file, no value or no answer, one line says so, the step ends
# green and the job goes on without the token, as before.
#
# Env: WATCH_TOKEN (the repository secret, may be empty), GITHUB_ENV, RUNNER_TEMP, the four deploy values above;
# WATCH_ENV_FILE (default /etc/souls/watch.env, the file on the host; tests point it at a stand-in).
set -uo pipefail

: "${GITHUB_ENV:?}"
hand_on() {
  echo "::add-mask::$1"
  [[ "$1" =~ ^[A-Za-z0-9._~+/=-]+$ ]] || { echo "token: none (the value is not one line of token characters)"; return 0; }
  printf 'WATCH_TOKEN=%s\n' "$1" >> "$GITHUB_ENV"
  echo "token: $2"
}

if [ -n "${WATCH_TOKEN:-}" ]; then hand_on "$WATCH_TOKEN" "the repository secret"; exit 0; fi

if [ -z "${DEPLOY_SSH_KEY:-}" ] || [ -z "${SIM_DEPLOY_KNOWN_HOSTS:-}" ] || [ -z "${SIM_DEPLOY_HOST:-}" ] || [ -z "${SIM_DEPLOY_USER:-}" ]; then
  echo "token: none (no repository secret, and no deploy key in this job's environment)"
  exit 0
fi

dir=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/look-token.XXXXXX") || { echo "token: none (no scratch folder)"; exit 0; }
trap 'rm -rf -- "$dir"' EXIT
umask 077
printf '%s\n' "$DEPLOY_SSH_KEY" > "$dir/key"
printf '%s\n' "$SIM_DEPLOY_KNOWN_HOSTS" > "$dir/known_hosts"

# Runs on the host, as root, from stdin: one line, `absent`, `empty` or `token <value>`.
host_script() {
  printf 'F=%q\n' "${WATCH_ENV_FILE:-/etc/souls/watch.env}"
  cat <<'HOST'
[ -r "$F" ] || { echo absent; exit 0; }
v=$(sed -n -E 's/^[[:space:]]*(export[[:space:]]+)?WATCH_TOKEN=//p' "$F" | tail -n 1)
v=${v%$'\r'}; v=${v#\"}; v=${v%\"}; v=${v#\'}; v=${v%\'}
[ -n "$v" ] || { echo empty; exit 0; }
printf 'token %s\n' "$v"
HOST
}

reply=$(host_script | ssh -i "$dir/key" -o IdentitiesOnly=yes -o UserKnownHostsFile="$dir/known_hosts" \
  -o StrictHostKeyChecking=yes -o BatchMode=yes -o ConnectTimeout=20 "$SIM_DEPLOY_USER@$SIM_DEPLOY_HOST" \
  'if [ "$(id -u)" = 0 ]; then exec bash -s; else exec sudo -n bash -s; fi' 2>/dev/null | tail -n 1)
case "$reply" in
  "token "*) hand_on "${reply#token }" "read from the host's watch env file" ;;
  absent) echo "token: none (the host has no watch env file)" ;;
  empty) echo "token: none (the host's watch env file has no WATCH_TOKEN)" ;;
  *) echo "token: none (the host did not answer)" ;;
esac
exit 0
