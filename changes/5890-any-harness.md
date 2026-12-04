---
type: feature
---
Away runs any agent program: `away on --harness custom "<program> ... {prompt} ... {cli}|{mcp}"`, with the same
environment, time limit and budget as Claude and Codex. `node eden.mjs mcp` serves the client's commands, Away's
included, as a local MCP server for harnesses that prefer tools.
