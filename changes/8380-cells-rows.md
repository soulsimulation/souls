---
type: internal
---
The engine reads a land edit's changed cells in place of whole terrain tiles (a cells row); no world writes them yet. An edit whose rows no longer apply when it commits, or that says it was planned on a version ahead of the world, is now refused by name.
