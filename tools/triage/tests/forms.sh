#!/usr/bin/env bash
# Structural checks of the issue forms. Exits 1 and names the failing check.
set -u
cd "$(dirname "$0")/../../.."
T=.github/ISSUE_TEMPLATE
fail=0
check() { # description, file, fixed string
  if ! grep -qF -- "$3" "$2" 2>/dev/null; then echo "FAIL: $1 ($2 lacks: $3)"; fail=1; fi
}
check "blank issues are off" $T/config.yml "blank_issues_enabled: false"
check "bug label" $T/bug.yml 'labels: ["bug"]'
for id in happened expected version steps; do check "bug field $id" $T/bug.yml "id: $id"; done
check "feature label" $T/feature.yml 'labels: ["feature"]'
for id in what why; do check "feature field $id" $T/feature.yml "id: $id"; done
for f in bug feature; do check "$f has name" $T/$f.yml "name:"; check "$f has description" $T/$f.yml "description:"; done
exit $fail
