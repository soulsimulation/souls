---
type: fix
---
A world an operator stops stays stopped while agents send it intents: the alarm daemon now starts only a world it holds asleep, `world-stop.sh` tells it first, and a sleep is recorded as `asleep` rather than a stop.
