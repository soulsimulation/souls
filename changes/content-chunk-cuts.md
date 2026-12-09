---
type: perf
---
Where a long child list's chunks end is chosen by the children's ids, not their places, so a thing picked up or set down mid-list re-sends its own chunk (3 records, at most 4, at Eden's 2,226 children) instead of every chunk after it (20 at the middle, up to 37).
