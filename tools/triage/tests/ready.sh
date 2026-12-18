#!/usr/bin/env bash
# Tests for tools/triage/ready.sh: the filter and the order of the ready list.
set -u
cd "$(dirname "$0")"
R=../ready.sh
fail=0
expect() { # name, expected, actual
  if [ "$2" != "$3" ]; then echo "FAIL: $1"; echo "--- expected"; echo "$2"; echo "--- actual"; echo "$3"; fail=1; fi
}
export READY_BRANCHES=fixtures/branches.txt

expect "order and exclusions" \
"#1  p0  Ticket 1
#2  p1  Ticket 2
#3  p1  Ticket 3
#5  p2  Ticket 5
#4  p2  Ticket 4
#6  p3  Ticket 6" \
"$(bash $R < fixtures/issues.json)"

expect "at most ten" "10" "$(bash $R < fixtures/many.json | wc -l | tr -d ' ')"

expect "empty list prints nothing" "" "$(echo '[]' | bash $R)"
echo '[]' | bash $R; expect "empty list exits 0" "0" "$?"
expect "two priority labels: the most urgent wins, null reactions ok" "#20  p0  Two labels" \
"$(bash $R < fixtures/twop.json)"
exit $fail
