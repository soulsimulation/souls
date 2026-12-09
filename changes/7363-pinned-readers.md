---
type: fix
---
Playtest seats, the rack build, the live and eval harnesses, and the tests that read the client now run the client release the worlds serve (or soul's own checkout through `SOUL_CLIENT_SRC`), never the old copy in `v2/client/src`.
