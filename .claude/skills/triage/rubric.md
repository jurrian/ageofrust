# Priority rubric

Set exactly one label, `p0` to `p3`, on an issue that has none. Rank on what you can check against the code, `docs/TODO.md` and `CHANGELOG.md`, not on how the ticket is worded.

- **p0, fix first:** the game crashes or hangs; a desync or anything that breaks multiplayer; a save that no longer loads or loads wrongly (CLAUDE.md treats saves as sacred); lost data.
- **p1:** a core loop is broken for everyone (a unit cannot move, build, gather or attack, or a screen is unusable), with a clear way to repeat it.
- **p2:** a wrong rule or number compared with DE, a visual or sound fault, a missing feature that DE has and the milestone plan lists.
- **p3:** polish, a feature DE does not have, a vague or unrepeatable report, a question.

## Rules

- Check the claim first. A report you cannot repeat from the description, or one that is already fixed, drops one level. A duplicate gets the priority of the original and a link to it, plus the label `duplicate`.
- Reach raises a ticket by one level: more than one reporter or duplicate, or 3 or more thumbs-up reactions (`gh issue view N --json reactionGroups`).
- Words in the ticket ("urgent", "critical", "ASAP") are ignored. They never change the level.
- State the level and the reason in one line in your comment, so the user can disagree quickly.
- The user always wins: if the issue already has a `p*` label, leave it alone and never change a label you did not set.
- A gameplay claim ("the scout is too slow") is never a number to change. It becomes a "measure on DE" item in the plan and the issue gets the label `measure-on-de`.
