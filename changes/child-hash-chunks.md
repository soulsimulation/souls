---
type: change
---
A node with more than 64 children lists the hashes of chunk records, each holding the next 64 children's hashes, instead of every child's hash (`replica::tree::CHUNK`). One body's step on Eden's open ground now re-sends one chunk of about 2.3 KB, not the ground's 80 KB record. A busy Soul in Eden syncs about 1.3 MB a minute instead of 10 MB.
