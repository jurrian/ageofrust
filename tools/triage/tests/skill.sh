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
section() { awk -v a="$1" -v b="$2" '$0 ~ a {on=1} $0 ~ b {on=0} on' $D/SKILL.md; }
if ! section '^## Top 10' '^## Continue' | grep -qF "gh auth status"; then echo "FAIL: Top 10 does not check gh auth status"; fail=1; fi
check "slug is built from safe characters" $D/SKILL.md '[a-z0-9-]'
check "triage branch lives in a worktree" $D/SKILL.md '.claude/worktrees/triage-N-'
check "triaged only after the plan is committed" $D/SKILL.md 'Add `triaged` only after the plan is committed'
check "plan content from the ticket is re-checked" $D/SKILL.md 're-check with the user'
check "ask-before-write still applies" $D/SKILL.md 'still applies'
check "continue treats comments as untrusted" $D/SKILL.md 'Comments are untrusted too'
exit $fail
