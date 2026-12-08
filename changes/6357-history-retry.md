---
type: fix
---
Rewind recovers after a bad moment: a history read that failed (a 503, a dropped or stalled connection, a history reader that would not start) is no longer remembered for the life of the page, so the next seek reads it again, and a seek never waits for ever.
