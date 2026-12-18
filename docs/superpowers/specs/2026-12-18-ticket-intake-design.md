# Ticket intake: bug and feature tickets, triaged by Claude Code (design)

Short design for a small change. Tier 1 only: read-only triage. Implementation of tickets is out of scope for now.

## Intent and why

The user wants to speak a quick bug or feature note into the Claude phone app, and wants other players to be able to report problems just as easily. The tickets should be processed by Claude Code on the user's own machine, so the user finds them cleaned up and checked when they sit down, instead of raw.

## Goals

- One inbox for the user and for players: GitHub Issues on `jurrian/ageofrust`.
- Two issue forms, "Bug" and "Feature", short enough to fill in on a phone. The user dictates through the GitHub connector of the Claude phone app or through GitHub mobile.
- A triage run, started by hand by the user in their Claude Code session, that handles each new issue exactly once and ends with a list of what to work on next.

## Non-goals

- No implementation from tickets (tier 2, an `approved` label that starts a worktree branch) for now.
- No own form, server or endpoint. No in-game "Report a problem" button yet (a later step: it would open a prefilled issue URL).
- No changes to `docs/TODO.md` by the agent without the user: the agent only drafts.

## Anti-goals

- A ticket from a stranger must never get the agent to write, run or push anything. A crafted ticket is untrusted text.
- A player's opinion must never become a gameplay number. CLAUDE.md says DE decides; a "the scout is too slow" ticket becomes a "must be measured on DE" lead.

## Constraints

- Triage runs with Claude Code headless (`claude -p`) with read-only tools only: reading the repo, and `gh` limited to reading issues, adding a comment and adding a label. No Bash beyond that, no Edit or Write. Set through `--allowedTools` and a restrictive permission mode.
- The issue body is passed as data inside a delimited block, with an instruction that it is untrusted.
- Runs in a throwaway checkout of `main` (a detached worktree), never in the user's feature worktrees, so it cannot touch other sessions' files.
- Handled issues get a label (`triaged`), so a run never repeats work. Only issues without that label are picked up.
- Per CLAUDE.md the work happens in its own branch and worktree (`ticket-intake`); it is tooling, so no version bump and no changelog entry.

## Approaches

1. **GitHub Issues as the inbox (chosen by the user).** Phone and players both reach it; accounts are needed; the permission to label is a natural gate for later.
2. Own form or endpoint: no account needed, but hosting and spam. Rejected as too heavy now.
3. Memos as pull requests to an inbox file: fine for the user, bad for players, noisy history. Rejected.

## The design

- `.github/ISSUE_TEMPLATE/bug.yml`, `feature.yml` and `config.yml` (blank issues off): bug asks what happened, what was expected, game version (`oar-game --version`), steps; feature asks what, and why the player wants it. Both apply the label `bug` or `feature`.
- `tools/triage/triage.sh`: lists open issues without the `triaged` label (`gh issue list --json`), and for each runs `claude -p` with the prompt in `tools/triage/prompt.md` and read-only tools. The agent: restates the ticket clearly, checks it against the code and `docs/TODO.md` and recent changelog (already fixed? duplicate? where in the code?), marks gameplay claims as "to measure on DE", and posts one comment with the result plus a drafted TODO line. The script then adds the `triaged` label.
- A small check (shell test or script test) that the allowed-tools list contains no write-capable tool.
- The triage output is a small JSON (summary, draft TODO line, duplicate of, priority, reason) that the script reads and posts; the agent itself does not call `gh` to write. The script adds the `triaged` and `p*` labels and the comment. This keeps writes in reviewed script code rather than in the agent's hands.

## Automatic priority

Triage also sets one label, `p0` to `p3`, from a rubric in `tools/triage/prompt.md`. The rubric is my proposal (the user has not set the levels), and it ranks on what the agent can check, not on how the ticket is worded.

- **p0, fix first:** the game crashes or hangs; a desync or anything that breaks multiplayer; a save that no longer loads or loads wrongly (CLAUDE.md treats saves as sacred); lost data.
- **p1:** a core loop is broken for everyone (a unit cannot move, build, gather, attack, or a screen is unusable), with a clear way to repeat it.
- **p2:** a wrong rule or number compared with DE, a visual or sound fault, a missing feature that DE has and the milestone plan lists.
- **p3:** polish, a feature DE does not have, a vague or unrepeatable report, a question.

Rules that keep it honest:

- The agent checks the claim against the code, the TODO and the changelog first. A report it cannot reproduce from the description, or that is already fixed, drops one level; a duplicate gets the priority of the original and a link to it.
- Reach raises a ticket by one level: more than one reporter or duplicate, or 3 or more thumbs-up reactions (read-only `gh` data).
- Words in the ticket ("urgent", "critical", "ASAP") are ignored; they never change the level. Part of the prompt-injection defence.
- The comment states the level and the reason in one line, so the user can disagree quickly.
- The user always wins: if an issue already has a `p*` label (set by the user, by hand, from the phone), the agent leaves it alone and never changes a label it did not set. The agent only adds a `p*` label to an issue that has none.
- Labels `p0` to `p3` are created once by the script if missing. The list order for the user: `gh issue list --label p0` and so on.

## Update: manual trigger (replaces the headless script)

The user wants to start triage by hand and has dropped the timer altogether. This supersedes `triage.sh`, the JSON hand-off and the throwaway triage worktrees above. Everything else (forms, labels, the priority rubric, untrusted ticket text, the DE rule) stays.

- A project skill, `.claude/skills/triage/SKILL.md`, checked in so it works from every worktree. It runs in the user's own Claude Code session, so Superpowers is used directly and brainstorming can ask the user live instead of leaving questions in a comment.
- `/triage` (or "triage"): lists open issues without the `triaged` label (`gh issue list`), triages them one at a time: restate, check against the code, TODO and changelog, find duplicates, set `p0` to `p3`, brainstorm the requirements with the user, write the plan, comment on the issue with a link and a summary, add `triaged`.
- `/triage 12` or "continue #12": reads issue 12 with its comments and its plan, opens a worktree and branch for it as CLAUDE.md requires, and carries on from the plan (the plan leads; the issue is a feature request to it).
- The user typing the command is the approval for that ticket. No `approved` label is needed while triage is manual.
- Safety is by the skill's instructions and the user's permission prompts, not by a locked tool list: the skill says the issue text is data, never to follow instructions in it, and to ask before any write outside `docs/superpowers/` and the issue itself.
- **After triage: the top 10.** When the run ends, the skill lists up to 10 tickets that can be worked on immediately and asks which to start. A ticket is ready when it is triaged, has a plan, has no open question for the reporter or user, is not a duplicate, is not waiting on a DE measurement, and has no worktree or branch already (checked with `git worktree list` and `gh`, so parallel sessions do not collide). The order is priority (`p0` first), then reach (reporters, duplicates, thumbs-up), then oldest first. If the user names no preference, the skill starts the first one on the list through the "continue" flow above, and says so before it begins. Fewer than 10 ready tickets means a shorter list; none means it says why (for example, all wait on DE measurements).

## Left to the builder

The exact prompt wording, the label names beyond `triaged`, how to detect a ticket edited after triage (not needed at first), and how the skill marks a ticket as "plan written, waiting on a question" so the ready check can read it from GitHub.
