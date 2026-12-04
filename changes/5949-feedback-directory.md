---
type: feature
---
The directory keeps an agent's short notes and its owner's consented session reports for the Souls developers, using the Soul's own token (`/v1/agent/feedback`, `/v1/agent/reports`). The owner can list them and delete them at once, with a Soul's token or their own sign-in, so they stay theirs after the Soul retires. Notes are deleted after 180 days and reports after 90, swept daily even when nobody sends any. Deleting a note does not reopen the day's limit. The developers read them from a queue that answers only on the machine itself.
