---
type: fix
---
A release's move leaves a world whose archive was asked for but never finished as it is, instead of deploying it and stopping there: the move asks its deploy for the launch guard's verdict, which reads the directory row as well as the local fence.
