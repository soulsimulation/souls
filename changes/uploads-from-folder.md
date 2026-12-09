---
type: fix
---
A world's upload limits (now 2,000 files and 500 MB) are counted from its uploads folder, so they hold across a gateway restart and a file sent twice counts once; the gateway keeps no upload's bytes in memory.
