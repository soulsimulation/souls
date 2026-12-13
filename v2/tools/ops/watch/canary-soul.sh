#!/usr/bin/env bash
# The canary's test Soul and its secret (#6532), in one run on the owner's own computer: everything but the approval.
#
#   v2/tools/ops/watch/canary-soul.sh
#
# 1. Fetches the released client from the world (soul.mjs, else eden.mjs) into a new private folder and checks its
#    .sha256, as a new person's agent does.
# 2. Asks the ordinary pairing for a new Soul named Canary in the unlisted world release-probe.
# 3. Prints the one command the owner runs on the production machine to approve it as an operator test Soul
#    (v2/docs/runbook/test-souls.md). Operator approval is refused anywhere but the directory's own loopback address
#    (operator.direct-only), so this step needs a shell on that machine.
# 4. Waits (up to 15 minutes) for the approval, starts the Soul, sees it stand in the world and wave once, ends it.
# 5. Puts the Soul's two home files into the repository secret CANARY_SOUL (canary.mjs --pack, straight into
#    `gh secret set`; the token is never printed), and, if the owner pastes one, the Discord webhook into
#    WATCH_DISCORD_WEBHOOK. Then it removes the folder and starts one run of the watcher's workflow.
#
# Needs Node 22.18 or later, curl, and gh signed in with the right to set this repository's secrets. Changes nothing on
# any machine but this one, the directory's pairing (a request) and the repository's secrets.
# CANARY_WORLD and CANARY_REPO name another world or repository (tests).
set -euo pipefail

world=${CANARY_WORLD:-https://soul.game/w/release-probe/}
world=${world%/}/
repo=${CANARY_REPO:-soulsimulation/soulsimulation}
here=$(cd "$(dirname "$0")" && pwd)
say() { printf '%s\n' "$*"; }
die() { printf 'canary-soul: %s\n' "$*" >&2; exit 1; }

for tool in node curl gh; do command -v "$tool" >/dev/null || die "needs $tool"; done
node -e 'const [a,b]=process.versions.node.split(".").map(Number);process.exit(a>22||(a===22&&b>=18)?0:1)' \
  || die "needs Node 22.18 or later (this is $(node --version))"
gh auth status >/dev/null 2>&1 || die "gh is not signed in: run gh auth login, then this again"
gh secret list --repo "$repo" >/dev/null 2>&1 || die "gh cannot read $repo's secrets: it needs the admin right on it"

client=
dir=$(mktemp -d)
chmod 700 "$dir"
trap '[ -z "$client" ] || node "$client" quit >/dev/null 2>&1 || true; rm -rf "$dir"' EXIT
cd "$dir"

say "1/5 Fetching the client from $world"
for name in soul.mjs eden.mjs; do
  if curl -fsS -o "$name" "$world$name" 2>/dev/null; then
    curl -fsS -o "$name.sha256" "$world$name.sha256" || die "no $name.sha256 at $world"
    want=$(awk '{print $1; exit}' "$name.sha256")
    got=$(node -e 'process.stdout.write(require("crypto").createHash("sha256").update(require("fs").readFileSync(process.argv[1])).digest("hex"))' "$name")
    [ "$want" = "$got" ] || die "$name does not match its .sha256"
    client=$dir/$name
    break
  fi
done
[ -n "$client" ] || die "the world serves neither soul.mjs nor eden.mjs at $world"

say "2/5 Asking to pair a new Soul named Canary"
node "$client" pair "$world" --name Canary >"$dir/pair.out" 2>"$dir/pair.err" || { cat "$dir/pair.err" >&2; die "pair refused"; }
log=$(find "$dir" -name pairing.log -print -quit)
[ -n "$log" ] || { cat "$dir/pair.err" >&2; die "pair left no pairing.log"; }
home=$(dirname "$log")
code=$(node -e 'const l=require("fs").readFileSync(process.argv[1],"utf8").split("\n").filter(s=>s.startsWith("{")).map(s=>JSON.parse(s)).findLast(x=>x.step==="approve");process.stdout.write(l?.code??"")' "$log")
[ -n "$code" ] || { cat "$dir/pair.err" >&2; die "pair printed no code"; }
slug=$(node -e 'const p=new URL(process.argv[1]).pathname.split("/").filter(Boolean);process.stdout.write(p[0]==="w"&&p[1]?p[1]:"")' "$world")
[ -n "$slug" ] || die "cannot read the world's name from $world"

cat <<EOF

3/5 Approve it on the production machine. In your usual terminal login there, paste this one line:

sudo bash -c 'A=\$(sed -n "s/.*--listen \\([^ \"]*\\).*/\\1/p" /etc/souls/directory.args); [ -n "\$A" ] || { echo "no --listen in /etc/souls/directory.args"; exit 1; }; node /srv/sim-worlds/production/v2/tools/ops/test-soul approve $slug $code --directory "http://\$A/"'

It should answer one line with "ok":true. The code is $code.
Waiting here for the approval (up to 15 minutes)...
EOF

# One JSON field of a command's last answer line, by a dotted path ("" when there is none). Only these fields are read:
# no answer's text is printed.
field() { node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{let v={};try{v=JSON.parse(s.trim().split("\n").at(-1))}catch{};const x=process.argv[1].split(".").reduce((o,k)=>o?.[k],v);process.stdout.write(x===undefined?"":String(x))})' "$1"; }
# `start` waits for the owner's answer (90 s each time) and, once approved, starts the Soul's client.
deadline=$((SECONDS + 900))
while :; do
  answer=$(node "$client" start 2>/dev/null || true)
  [ "$(printf '%s' "$answer" | field ok)" = true ] && break
  case $(printf '%s' "$answer" | field code) in
    declined|expired|refused|pairing-refused) die "the pairing was declined or ended: run this again for a new code" ;;
  esac
  [ $SECONDS -lt $deadline ] || die "no approval within 15 minutes: run this again for a new code"
done

say "4/5 Approved and started. Checking it stands in the world, one wave, then ending it"
in_world=
for _ in $(seq 60); do
  in_world=$(node "$client" status 2>/dev/null | field in_world) || true
  [ "$in_world" = true ] && break
  sleep 1
done
[ "$in_world" = true ] || die "the Soul is not in the world after 60 s"
phase=$(node "$client" act wave --wait 2>/dev/null | field phase) || true
case $phase in done|resolved) ;; *) die "the wave did not end done (phase: ${phase:-none})" ;; esac
node "$client" quit >/dev/null 2>&1 || true
say "   in the world: yes; wave: done"

say "5/5 Writing the secret CANARY_SOUL (the token is never shown)"
node "$here/canary.mjs" --pack "$home" | gh secret set CANARY_SOUL --repo "$repo"
printf 'Paste the Discord webhook for alerts and press Enter (or just press Enter to skip; alerts then go to a GitHub issue): '
read -rs hook || hook=
echo
if [ -n "$hook" ]; then
  case $hook in https://discord.com/api/webhooks/*|https://discordapp.com/api/webhooks/*) ;; *) die "that is not a Discord webhook address; CANARY_SOUL is set, run only the webhook step again with: gh secret set WATCH_DISCORD_WEBHOOK --repo $repo" ;; esac
  printf '%s' "$hook" | gh secret set WATCH_DISCORD_WEBHOOK --repo "$repo"
  say "   WATCH_DISCORD_WEBHOOK set"
fi
gh workflow run watch.yml --ref main --repo "$repo" >/dev/null
say "Done. The canary's first run has started: https://github.com/$repo/actions/workflows/watch.yml"
say "Its canary job should print one line with \"ok\":true within about 5 minutes."
