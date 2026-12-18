#!/usr/bin/env bash
# The tickets that can be worked on right now, best first, at most 10.
#
#   gh issue list --json number,title,labels,createdAt,reactionGroups --limit 200 | tools/triage/ready.sh
#
# Ready: labelled `triaged` and one of p0..p3; not `needs-answer`, `measure-on-de` or `duplicate`;
# no branch or worktree named issue-N-* yet. Order: priority, then thumbs-up (most first), then oldest.
# Reach through duplicates and reporters is already in the priority label (see the triage rubric),
# so it is not counted again here.
#
# READY_BRANCHES: a file with existing branch and worktree names, one per line
# (default: `git worktree list` plus `git branch`).
set -euo pipefail

branches=${READY_BRANCHES:-}
if [ -z "$branches" ]; then
  branches=$(mktemp)
  trap 'rm -f "$branches"' EXIT
  { git worktree list; git branch --format='%(refname:short)'; } > "$branches"
fi

jq -r --rawfile b "$branches" '
  def prio: [.labels[].name | select(test("^p[0-3]$"))] | sort | first // null;
  def names: [.labels[].name];
  def up: ([.reactionGroups[]? | select(.content == "THUMBS_UP") | .users.totalCount] | add) // 0;
  [ .[]
    | select(names | index("triaged"))
    | select(prio != null)
    | select((names | index("needs-answer") or index("measure-on-de") or index("duplicate")) | not)
    | (.number | tostring) as $n
    | select(($b | test("issue-" + $n + "-")) | not)
  ]
  | sort_by([prio, -up, .createdAt])
  | .[:10][]
  | "#\(.number)  \(prio)  \(.title)"
'
