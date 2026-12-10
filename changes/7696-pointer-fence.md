---
type: fix
---
A restore pointer that a fenced writer put past a takeover's first record is skipped by a rebuild, not adopted by the takeover, and replaced by its first checkpoint.
