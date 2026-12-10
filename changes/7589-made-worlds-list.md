---
type: fix
---

The release checks' clean-up lists the worlds it made through the directory's new `POST /v1/worlds/mine` (the signed-in creator's own worlds, unlisted ones too), which soul.game sends to the directory, instead of `GET /v1/worlds`, which the site answers 404, so the worlds a check makes are archived again.
