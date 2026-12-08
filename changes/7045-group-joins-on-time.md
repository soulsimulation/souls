---
type: fix
---
Souls joining a big group keep their connections on a busy machine: the words kept for each Soul are now written to disk away from the threads that answer everyone, and one read of the world checks an event for every Soul it reaches.
