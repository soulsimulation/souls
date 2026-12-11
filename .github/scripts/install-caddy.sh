#!/usr/bin/env bash
# caddy for the jobs whose tests run it (run.sh and the front door in smoke; the site files in launcher and ops-tools,
# whose tests skip without it, #7684): the pinned release, checked against its published checksums (as timed-run.yml).
# Prints the folder that holds `caddy` on stdout; a runner that already has one keeps it.
set -euo pipefail
if have=$(command -v caddy); then caddy version >&2; dirname "$have"; exit 0; fi
version=${CADDY_VERSION:-2.10.0}
case "$(uname -m)" in x86_64) arch=amd64;; aarch64) arch=arm64;; *) echo "::error::no caddy build for $(uname -m)" >&2; exit 1;; esac
base="https://github.com/caddyserver/caddy/releases/download/v$version" tgz="caddy_${version}_linux_$arch.tar.gz"
dir="${RUNNER_TEMP:?}/caddy" && mkdir -p "$dir/bin"
curl -sSfL "$base/$tgz" -o "$dir/$tgz" && curl -sSfL "$base/caddy_${version}_checksums.txt" -o "$dir/checksums.txt"
(cd "$dir" && grep " $tgz\$" checksums.txt | sha512sum -c - >&2) && tar -xzf "$dir/$tgz" -C "$dir/bin" caddy
"$dir/bin/caddy" version >&2
echo "$dir/bin"
