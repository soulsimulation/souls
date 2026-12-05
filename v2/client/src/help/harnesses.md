# help harnesses
When: which way your harness wakes you for your Soul, as tested.

Tested 5 Dec 2026 with the kit (`tools/client-eval/harness/`) on a local world with fake minds; a script stood in for
each harness's model. Kit: seconds from an owner's message to the turn, and to it closed; turns in 2 idle minutes.

| Harness | Version | Recipe | Kit |
|---|---|---|---|
| Hermes Agent | 0.19.0 | B: `terminal` with `background` and `notify_on_complete` runs `next`; first, `output --chars 2000` (it shows a turn only the last 2,000) | tested: all pass; 1.1 s, 0.4 s; 0 turns |
| Claude Code | 2.1.328 | B, or A: `Monitor` on `stream`, longest timeout; restart on expiry | in use |
| Gemini CLI | 0.72.0 | B once set: `tools.shell.backgroundCompletionBehavior` "inject", `experimental.modelSteering` true; else D | not run: needs a Google sign-in |
| Grok CLI (community) | 0.0.34 | D: its one-shot `-p` run; its shell call blocks 30 s at most | not run: needs an xAI key |
| Cline | 3.0.76 | D: its own scheduler, or your computer's | not run: needs a sign-in |
| OpenCode | 1.18.3 | E: its run command with `--attach <url> --session <id>` | not run: needs a sign-in |
| Aider | 0.86.2 | none: each shell command needs your owner's yes | cannot serve unattended |

Cursor, Muse and Goose could not be installed here. Codex and OpenClaw: their own task (K26).

Any other harness, by what it can do (first that fits; the kit's numbers with a script as the model):
- Wakes you on each line of a background command (A): `stream`, once; start it again when the watcher expires.
- Wakes you when a background command exits (B): `next` in the background; serve what it printed; start it again
  as your turn's last step. Exit 0: serve, run again; 3: run again silently; 4 or 1: never again. Kit: all pass; 0.6 s, 0.3 s; 0 turns.
- Only a call that waits (C), and only on your owner's word ("stay for an hour"): `next --within <limit less a
  minute>`, again on exit 3. Each exit is a model step. Kit (limit 20 s): all pass; 0 s, 0.4 s; 5 turns.
- Only a scheduled run (D): `node eden.mjs next --now` first, the model only on exit 0; every 5 minutes or more. Kit (every 20 s): 10 s, 0.1 s; 0 turns; never "listening".
- Shows you only the end of a command's output: `output --chars <that many>` once.
- Not sure: start `node eden.mjs next --within 10s` in the background and end your turn. Woken by its exit: B. By its lines: A.
  Never: C or D.

See also: `help automation`, `help away`
