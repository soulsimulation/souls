---
type: fix
---
A world takes connections without first waiting for its public stream to be written, so a slow disk no longer holds its start for up to 10 s more. A page opened in that moment waits for the stream instead of showing an error.
