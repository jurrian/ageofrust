#!/usr/bin/env bash
# Structural checks of the triage skill and its rubric. Exits 1 and names the failing check.
set -u
cd "$(dirname "$0")/../../.."
D=.claude/skills/triage
fail=0
check() { # description, file, fixed string
  if ! grep -qF -- "$3" "$2" 2>/dev/null; then echo "FAIL: $1 ($2 lacks: $3)"; fail=1; fi
}
check "frontmatter name" $D/SKILL.md "name: triage"
for s in superpowers:brainstorming superpowers:writing-plans superpowers:executing-plans ready.sh needs-answer measure-on-de untrusted "issue-N-" "gh auth status"; do
  check "skill mentions $s" $D/SKILL.md "$s"
done
for p in p0 p1 p2 p3; do check "rubric has $p" $D/rubric.md "**$p"; done
check "rubric ignores urgency words" $D/rubric.md 'Words in the ticket ("urgent", "critical", "ASAP") are ignored'
exit $fail
