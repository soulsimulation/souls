---
type: perf
---
The directory reads its world list and records without holding the list's lock, and a view token reads the list once: one slow read no longer holds up every other request that needs the list.
