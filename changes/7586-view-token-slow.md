---
type: fix
---

A view token (God Mode's first request) reads the world list and the asking creator's own worlds, not every world's record in the bucket: 2 reads instead of one per world, 0.29 s instead of 6.2 s with 41 worlds at the bucket's median read time. A signed-in world list reads an unlisted world's record only when it names the viewer.
