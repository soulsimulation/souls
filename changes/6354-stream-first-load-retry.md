---
type: fix
---
A world page whose first stream read is refused or stalls (a 503, a dropped connection, a release swapping the stream) tries again and draws, instead of staying on "This world's stream is not available right now." until a reload.
