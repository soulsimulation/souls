---
type: perf
---
Eden no longer stalls its arrival on shader status checks: a production build skips the synchronous shader link-status reads for every world and device.
