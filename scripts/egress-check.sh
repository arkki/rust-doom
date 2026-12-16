#!/usr/bin/env bash
# Egress probe for Docker sandbox machines: reports which registry hosts the
# sandbox network policy actually permits, from inside the machine.
#
# The sandbox proxies TLS with a CONNECT allowlist that answers denied hosts
# with "403 blocked by network policy: <host>". That response is the only
# trustworthy signal: `sbx policy allow network` writes to the host-side policy
# store, so a rule that was mistyped, scoped to another profile, or added after
# the machine was provisioned all look identical from the host. Run this instead.
#
# Cargo needs three names, and the wildcard covers only two of them:
#   index.crates.io   sparse registry index (default since Cargo 1.70)
#   static.crates.io  .crate downloads, referenced by the index
#   crates.io         web API, `cargo search`, `cargo publish`
#
# Exits 1 when a host Cargo cannot build without is denied.
#
# Deliberately no `set -e`: denied hosts are expected, not script errors.
set -uo pipefail
cd "$(dirname "$0")/.."

TIMEOUT=${TIMEOUT:-6}

proxy=${HTTPS_PROXY:-${https_proxy:-}}
if [ -z "$proxy" ]; then
    echo "no proxy in \$HTTPS_PROXY: this machine appears to have direct egress" >&2
    exit 0
fi
proxy=${proxy#*://}
PROXY_HOST=${proxy%%:*}
PROXY_PORT=${proxy##*:}

required=${1:-index.crates.io static.crates.io}
optional=${2:-"crates.io github.com objects.githubusercontent.com registry.npmjs.org"}

verdict() {
    # curl answers 000 both for a denied tunnel and for a dead host, so the
    # proxy's own rejection text is fetched only once curl has failed.
    local host=$1 code detail status
    code=$(curl -sS -o /dev/null -w '%{http_code}' --max-time "$TIMEOUT" \
        "https://$host/" 2>/dev/null)
    case "$code" in
        000 | "") ;;                      # tunnel refused: ask the proxy why
        *) echo "allow|"; return ;;
    esac
    detail=$(timeout "$TIMEOUT" bash -c '
        exec 3<>"/dev/tcp/$0/$1" || exit 1
        printf "CONNECT %s:443 HTTP/1.1\r\nHost: %s:443\r\n\r\n" "$2" "$2" >&3
        head -c 512 <&3
    ' "$PROXY_HOST" "$PROXY_PORT" "$host" 2>/dev/null) || { echo "unknown|proxy unreachable"; return; }
    status=$(printf '%s\n' "$detail" | head -n 1 | tr -d '\r' | awk '{print $2}')
    detail=$(printf '%s\n' "$detail" | tr -d '\r' | tail -n +2 \
        | grep -vE '^(Content-|$|Connection-)' | paste -sd ' ' -)
    case "$status" in
        200)  echo "allow|tunnel opened, HTTPS request failed" ;;
        403)  echo "deny|$detail" ;;
        *)    echo "other|HTTP $status $detail" ;;
    esac
}

fail=0
echo "== proxy $PROXY_HOST:$PROXY_PORT"
for host in $required; do
    v=$(verdict "$host")
    case "$v" in
        allow*) printf '  %-32s allowed\n' "$host" ;;
        deny*)  printf '  %-32s BLOCKED  %s\n' "$host" "${v#deny|}"; fail=1 ;;
        *)      printf '  %-32s unknown  %s\n' "$host" "${v#other|}" ;;
    esac
done

echo "== auxiliary hosts"
for host in $optional; do
    v=$(verdict "$host")
    case "$v" in
        allow*) printf '  %-32s allowed\n' "$host" ;;
        deny*)  printf '  %-32s blocked\n' "$host" ;;
        *)      printf '  %-32s unknown  %s\n' "$host" "${v#other|}" ;;
    esac
done

if [ "$fail" -ne 0 ]; then
    cat <<'EOF'

Cargo cannot fetch registry crates until the hosts above are permitted. On the
host machine, reapply with bare hostnames (an `:443` suffix is not part of the
SNI name and the entry silently never matches) and include the apex, then
recreate the machine: provisioned sandboxes render their allowlist at launch.

  sbx --cloud policy allow network crates.io index.crates.io static.crates.io

Until then, dependencies from GitHub still work: git egress is permitted, so
`dep = { git = "https://github.com/owner/repo", branch = "main" }` builds here.
EOF
    exit 1
fi

echo "registry egress permitted"
