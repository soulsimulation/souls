---
type: internal
---
A release step that pipes its command into `tee` now fails when the command fails: the release workflows and seven others run bash with `pipefail`, and a test names any workflow step that pipes into `tee` without it.
