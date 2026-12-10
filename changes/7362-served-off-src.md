---
type: internal
---
The world side of the served client no longer builds or tests the old copy in v2/client/src: its tests drive the pinned `soul` release (or a stand-in set where only serving is checked), and install-v2 serves the pinned release.
