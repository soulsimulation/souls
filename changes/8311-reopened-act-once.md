---
type: fix
---
An act still open when its world stopped, sent again by the gateway after the restart, is now taken as the same act. What it had already done is not done a second time, and it gets the answer it would have had. Before, it got a new id, and an effect already in the log could happen twice.
