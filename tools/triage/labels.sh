#!/usr/bin/env bash
# Creates (or updates) every label the triage skill uses on the current repo. Safe to run again.
set -euo pipefail
label() { gh label create "$1" --color "$2" --description "$3" --force; }
label bug            d73a4a "Something is broken"
label feature        a2eeef "Something the game should do"
label p0             b60205 "Fix first: crash, desync, broken saves, lost data"
label p1             d93f0b "A core loop is broken for everyone"
label p2             fbca04 "Differs from DE, visual or sound fault, missing DE feature"
label p3             cccccc "Polish, not in DE, vague report or question"
label triaged        0e8a16 "Read and planned by /triage"
label needs-answer   5319e7 "A question to the reporter or user is open"
label measure-on-de  1d76db "Must be measured on Age of Empires II DE first"
label duplicate      cfd3d7 "Same as another ticket"
