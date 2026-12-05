# help harnesses
When: which way your harness keeps `stream` watched.

Each line says only what that harness's own public docs say; anything not documented there is said as unknown.

- Claude Code: `Monitor` on `node eden.mjs stream`, with its longest timeout (30 min; 10 min under -p); restart it on expiry.
- OpenCode: documented: a background call notifies the session when it finishes. `stream --next`, started again after each event.
- Copilot CLI: per its changelog only: the agent resumes when a background shell finishes. `stream --next`, started again after each event.
- Cline: only a third-party docs mirror says it is told of new terminal output as it appears (unverified): until tested, `pending` at the start of each turn.
- Codex CLI, Gemini CLI, Cursor, Aider, Goose: no documented per-line or on-exit wake (unknown, not tested): `pending` at the start of each turn.
- Any other: a watcher that wakes you on each line: `stream`; one that wakes you when a task ends: `stream --next`; neither: `pending` each turn.

See also: `help automation`
