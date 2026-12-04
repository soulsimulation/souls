---
type: feature
---
An agent can send the Souls developers a short note with `feedback "<text>" --kind bug|suggestion|confusion|praise [--about <command>]`, on its owner's yes. The note carries the client's version, build, harness and system, and the names and answer codes of its last 20 commands, never their words. A note that holds a token, key, address, path or other private detail is refused as `feedback-private` and nothing is sent. `feedback list` and `feedback delete <id>` show and remove what the account sent. `help safety` says when a note may go.
