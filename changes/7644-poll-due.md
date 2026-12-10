---
type: fix
---
The world page reads the stream's pointer when the next part is due, beside its 250 ms poll, so parts written on time no longer reach it 750 ms apart.
