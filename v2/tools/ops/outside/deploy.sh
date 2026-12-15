#!/usr/bin/env bash
# The outside check's worker at the CDN provider (#8112; v2/docs/runbook/alerts.md, "The outside check").
#
#   bash v2/tools/ops/outside/deploy.sh check    # bundles the worker without deploying it (no credentials needed)
#   bash v2/tools/ops/outside/deploy.sh deploy   # makes its KV namespace once, sets its alert secret, deploys it
#   bash v2/tools/ops/outside/deploy.sh stop     # keeps the worker, takes away its schedule: no more looks or messages
#   bash v2/tools/ops/outside/deploy.sh start    # gives it its schedule again (the same as deploy)
#   bash v2/tools/ops/outside/deploy.sh remove   # deletes the worker and its KV namespace
#   bash v2/tools/ops/outside/deploy.sh tail     # its log, live: one line a run, `outside check: ok` or the problems
#
# Needs, in the environment, never in a file here:
#   CLOUDFLARE_API_TOKEN   an API token on the account with "Workers Scripts: Edit" and "Workers KV Storage: Edit"
#   CLOUDFLARE_ACCOUNT_ID  the account
#   for deploy/start, one of:
#     OUTSIDE_GITHUB_TOKEN_FILE   a file holding one fine-grained GitHub token with only "Issues: read and write" on this
#                                 repository: the messages go to the issue `Souls watcher`, as the watcher's do
#     OUTSIDE_DISCORD_WEBHOOK_FILE  a file holding the watcher's Discord channel webhook
# The secret is passed to the provider on wrangler's standard input; it is never printed or written here.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
WRANGLER=(npx --yes wrangler@4.173.1)
gen="$root/.local/outside"
mkdir -p "$gen"

need() { [[ -n ${!1:-} ]] || { echo "outside: $1 is not set" >&2; exit 2; }; }

# The config deployed: the committed one, with the KV namespace's id and the given crons.
config() {
  local id=$1 crons=$2
  sed -e "s|^main = \"worker.mjs\"|main = \"$here/worker.mjs\"|" -e "s|^crons = .*|crons = $crons|" "$here/wrangler.toml" > "$gen/wrangler.toml"
  [[ -n $id ]] && printf '\n[[kv_namespaces]]\nbinding = "STATE"\nid = "%s"\n' "$id" >> "$gen/wrangler.toml"
  echo "$gen/wrangler.toml"
}

# The id of the KV namespace `souls-outside-check-state`, made when missing.
kv_id() {
  local title=souls-outside-check-state list id
  list=$("${WRANGLER[@]}" kv namespace list)
  id=$(node -e 'const l = JSON.parse(require("fs").readFileSync(0, "utf8")); process.stdout.write(l.find((n) => n.title === process.argv[1])?.id ?? "")' "$title" <<<"$list")
  if [[ -z $id ]]; then
    "${WRANGLER[@]}" kv namespace create "$title" >/dev/null
    list=$("${WRANGLER[@]}" kv namespace list)
    id=$(node -e 'const l = JSON.parse(require("fs").readFileSync(0, "utf8")); process.stdout.write(l.find((n) => n.title === process.argv[1])?.id ?? "")' "$title" <<<"$list")
  fi
  [[ -n $id ]] || { echo "outside: the KV namespace $title could not be made" >&2; exit 1; }
  echo "$id"
}

secret() {
  local cfg=$1
  if [[ -n ${OUTSIDE_GITHUB_TOKEN_FILE:-} ]]; then
    tr -d '\n' < "$OUTSIDE_GITHUB_TOKEN_FILE" | "${WRANGLER[@]}" secret put GITHUB_TOKEN --config "$cfg" >/dev/null
    echo "outside: the messages go to the issue Souls watcher"
  elif [[ -n ${OUTSIDE_DISCORD_WEBHOOK_FILE:-} ]]; then
    tr -d '\n' < "$OUTSIDE_DISCORD_WEBHOOK_FILE" | "${WRANGLER[@]}" secret put DISCORD_WEBHOOK --config "$cfg" >/dev/null
    echo "outside: the messages go to the Discord channel"
  else
    echo "outside: set OUTSIDE_GITHUB_TOKEN_FILE or OUTSIDE_DISCORD_WEBHOOK_FILE" >&2; exit 2
  fi
}

case ${1:-} in
  check)
    cfg=$(config 00000000000000000000000000000000 '["*/5 * * * *"]')
    "${WRANGLER[@]}" deploy --dry-run --outdir "$gen/bundle" --config "$cfg"
    ;;
  deploy | start)
    need CLOUDFLARE_API_TOKEN; need CLOUDFLARE_ACCOUNT_ID
    cfg=$(config "$(kv_id)" '["*/5 * * * *"]')
    "${WRANGLER[@]}" deploy --config "$cfg"
    secret "$cfg"
    echo "outside: deployed; it looks every five minutes"
    ;;
  stop)
    need CLOUDFLARE_API_TOKEN; need CLOUDFLARE_ACCOUNT_ID
    cfg=$(config "$(kv_id)" '[]')
    "${WRANGLER[@]}" deploy --config "$cfg"
    echo "outside: stopped; no looks and no messages until start"
    ;;
  remove)
    need CLOUDFLARE_API_TOKEN; need CLOUDFLARE_ACCOUNT_ID
    id=$(kv_id)
    "${WRANGLER[@]}" delete --name souls-outside-check --force
    "${WRANGLER[@]}" kv namespace delete --namespace-id "$id" --force
    echo "outside: removed"
    ;;
  tail)
    need CLOUDFLARE_API_TOKEN; need CLOUDFLARE_ACCOUNT_ID
    "${WRANGLER[@]}" tail souls-outside-check
    ;;
  *) sed -n '3,9p' "$0"; exit 2 ;;
esac
