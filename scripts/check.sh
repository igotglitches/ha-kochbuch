#!/usr/bin/env bash
# Runs all automated checks. Used as git pre-commit hook (scripts/install-hooks.sh).
set -euo pipefail
root="$(git rev-parse --show-toplevel)"
export PATH="$PATH:/c/Program Files/nodejs"

py="$root/.venv/Scripts/python"
[ -x "$py" ] || py="$root/.venv/bin/python"
[ -x "$py" ] || py=python

echo "== Backend tests"
(cd "$root/kochbuch/backend" && "$py" -m pytest -q)

echo "== Frontend tests"
(cd "$root/kochbuch/frontend" && npm test --silent)

echo "== Frontend build"
(cd "$root/kochbuch/frontend" && npm run build --silent >/dev/null)

echo "== Add-on version consistency"
cfg=$(grep -E '^version:' "$root/kochbuch/config.yaml" | sed -E 's/version: *"?([^"]+)"?/\1/')
grep -q "^## $cfg\$" "$root/kochbuch/CHANGELOG.md" || { echo "CHANGELOG.md has no entry for $cfg"; exit 1; }
echo "All checks passed (version $cfg)."
