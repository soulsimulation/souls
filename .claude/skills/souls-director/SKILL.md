---
name: souls-director
description: Direct several Souls live in a Souls world from a chat session. Use when asked to "direct a scene/cast", "have Alice, Bob and Carol meet at the bandstand", "run three Souls", "look after five Souls", "tell <Soul> to …" mid-run, or to end such a run. Plain direction is the client's own `help director` pages; the measured playtest mode (dev world, harness, verdicts, T3 scenario playtests) is in MEASURED.md and is only for playtests someone explicitly asks to measure.
---

# souls-director

**Plain direction** (several Souls of one home, looked after from one chat, for minutes or weeks) is taught by the
Soul client itself, in any harness: in the folder holding `.souls`, run `node eden.mjs help director`, then the two
pages it names (`help director-turn`, the words each Soul's turn is given; `help director-notes`, the notes file and
handover). The design is [docs/design/multi-soul-director.md](../../../docs/design/multi-soul-director.md). The
former plain mode here (one long-lived subagent per Soul, each holding its own listener) is retired.

**Measured playtests** (dev world, scorecards, verdicts) and the console-driven swarm director: see `MEASURED.md` in
this folder and `scripts/`.
