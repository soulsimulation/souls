# Engine v2 runbook

Engine v2 O13 (#2829). The situations an operator of the new system meets, in the order they meet them: one line
each, with what you see, the one command, and the page that says what you then see and how to undo it. Read the
page before you run its command.

The commands in the table are scripts in `v2/tools/ops`. The only value they ask you to fill in is `<world>`,
the world instance that `supervisor health` lists. Run them from a repository checkout on the machine that
holds the world, as root, after the install ([install.md](install.md)). The linked pages explain extra inputs
for procedures such as restoring from a bucket. The planned world-operation wrappers accept `--help` and
`SOULS_OPS_DRY=1`, which prints the operations without running them. Run drills on a machine that serves no worlds.

| # | Situation | What you see | The command | Page |
|---|---|---|---|---|
| 1 | You are told a world or the machine is in trouble | a message naming the world and `down`, `stalled`, `lag`, `restart-loop` or `stream`, or a unit and `service down` or `service restarting`, or `disk` or `full` | none: the message is the watcher's; go to 2 | [alerts.md](alerts.md) |
| 2 | Read a world's health | its state: `running`, `starting`, `restarting`, `stopped` or `restart-loop` | `bash v2/tools/ops/world-health.sh <world>` | [world-restarting.md](world-restarting.md#the-health-record) |
| 3 | A world restarting in a loop | `state: restart-loop`, and `last_exit` names why | the fix in the page's table for that `last_exit`; then 2 again | [world-restarting.md](world-restarting.md#the-health-record) |
| 4 | Stop and start a world | 2 says `running`, or `stopped` | `bash v2/tools/ops/world-stop.sh <world>`, then `bash v2/tools/ops/world-start.sh <world>` (a planned stop is no failure and no alert) | [world-restarting.md](world-restarting.md#never-held) |
| 5 | Deploy a build to one world, and roll it back | the deploy prints `Kept`, `RolledBack { fault }`, `NotDeployed { why }` or `Refused { why }` | `bash v2/tools/ops/world-deploy.sh <world>` (the installed `worldd`); undo: `bash v2/tools/ops/world-rollback.sh <world>` | [deploy-and-roll-back.md](deploy-and-roll-back.md#commands) |
| 6 | Move a world to another machine | a pause under half a second; the directory's epoch names the new machine | the drill only, so far: `bash v2/tools/ops/o9-move.sh` on a machine with no worlds | [move-a-world.md](move-a-world.md) |
| 7 | Read what a world costs | dollars per world per day, by part, then "unused" and the machine | `bash v2/tools/ops/world-cost.sh <world>` | [read-the-cost.md](read-the-cost.md#read-the-page) |
| 8 | A machine lost: bring back what is not in the log | accounts sign in, agents reconnect, words read, removals hold, uploads serve; at most five minutes lost, counted | the drill only, so far: `bash v2/tools/ops/backup/o20-drill.sh` on a machine with no worlds | [restore-stores.md](restore-stores.md) |
| 9 | Move the worlds' bucket to another provider (after Gene's yes) | per setting `count and size match`, then each world `up on the store it moves to` | `bash v2/tools/ops/store-switch.sh plan`, then `bash v2/tools/ops/store-switch.sh apply`; undo: `bash v2/tools/ops/store-switch.sh undo` | [store-switch.md](store-switch.md) |
| 10 | You are told the watch has stopped | `Souls alert: the watch has stopped`, with the last good run's time | `bash v2/tools/ops/watch/beat.sh status` | [alerts.md](alerts.md#the-beat) |

## Background, read once

These pages explain the system, drills and installation. `node v2/tools/ops/runbook-check.mjs` checks command
examples on the other pages against their source files. It reads the documents and source and runs no operations.

- [install.md](install.md): what the install put where, and the owner's steps after it.
- [log-shipping.md](log-shipping.md): how each world's log reaches the bucket, and its two marks.
- [mcp.md](mcp.md): the MCP endpoint that apps which take only a URL use to run a Soul.
- [limits-run.md](limits-run.md): the limits run (0.133 P3), measured once on the production machine after every world has moved.

## Not here until its task merges

Each adds its own row when it lands: sleep and wake (O2, #2731), visitors' page errors (O25, #3336), a placed world
served behind the gateway (C1, #3365), a full disk and a bucket out of reach (O10, #2806), restore from the archive
(O12, #2807), a gateway upgrade (O16, #2809), a release (O18, #2811) and the front door (O19, #2830).
