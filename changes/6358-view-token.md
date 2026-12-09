---
type: fix
---
A signed-in page whose Souls are not in the world on screen keeps its view token instead of asking for a new one every 5 seconds, and its sockets back off to a minute and wait while the tab is hidden.
