#!/usr/bin/env bash
# Quality gates (docs/design/0001-implementation-plan.md, section 5).
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== cargo fmt --check"
cargo fmt --check

echo "== cargo clippy -D warnings"
cargo clippy --workspace --all-targets -- -D warnings

echo "== cargo test"
cargo test --workspace

echo "== no floating point in simulation or renderer"
if grep -rEn '\b(f32|f64|f32::|f64::)\b' crates/doom-core/src crates/doom-render/src; then
    echo "FAIL: floating point found in doom-core or doom-render" >&2
    exit 1
fi

echo "== licence scan (dependencies)"
# No external dependencies yet; the scan becomes meaningful at milestone M7.
# Lines that are not our own workspace crates are external dependencies and
# must be audited for GPL-2 compatibility (ADR 0001, decision 12).
external=$(cargo tree --workspace -e normal --prefix none 2>/dev/null \
    | grep -vE '^doom(-[a-z]+)? v[0-9]' || true)
if [ -n "$external" ]; then
    echo "external dependencies to audit for GPL-2 compatibility:"
    echo "$external"
fi

echo "all checks passed"
