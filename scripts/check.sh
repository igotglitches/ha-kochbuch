#!/usr/bin/env bash
# Runs all automated checks. Used as git pre-commit hook (scripts/install-hooks.sh).
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
export PATH="$PATH:/c/Program Files/nodejs"

export PATH="$PATH:$HOME/.cargo/bin"
# Windows: the GNU Rust toolchain needs the WinLibs MinGW tools (see DEVELOPMENT.md)
for d in "${LOCALAPPDATA:-/nonexistent}"/Microsoft/WinGet/Packages/BrechtSanders.WinLibs.*/mingw64/bin; do
  if [ -d "$d" ]; then export PATH="$d:$PATH"; fi
done

echo "== Backend checks and tests"
(cd "$root/kochbuch/backend" && cargo fmt --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q)

echo "== Frontend tests"
(cd "$root/kochbuch/frontend" && npm test --silent)

echo "== Frontend build"
(cd "$root/kochbuch/frontend" && npm run build --silent >/dev/null)

echo "== Add-on version consistency"
cfg=$(grep -E '^version:' "$root/kochbuch/config.yaml" | sed -E 's/version: *"?([^"]+)"?/\1/')
grep -q "^## $cfg\$" "$root/kochbuch/CHANGELOG.md" || { echo "CHANGELOG.md has no entry for $cfg"; exit 1; }
echo "All checks passed (version $cfg)."
