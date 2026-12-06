#!/usr/bin/env bash
root="$(git rev-parse --show-toplevel)"
printf '#!/usr/bin/env bash\nexec "%s/scripts/check.sh"\n' "$root" > "$root/.git/hooks/pre-commit"
chmod +x "$root/.git/hooks/pre-commit"
echo "pre-commit hook installed"
