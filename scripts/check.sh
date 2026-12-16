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
if cargo tree --workspace -e normal --depth 1 2>/dev/null | grep -vqE 'doom|^$'; then :; fi
cargo tree --workspace -e normal | grep -E '^\S' | grep -vE 'doom|workspace' | while read -r dep; do
    echo "external dependency: $dep"
done

echo "all checks passed"
