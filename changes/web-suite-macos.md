---
type: fix
---
`tools/test-harness/web-suite.sh` finds the web unit tests on macOS too: it filters with `grep -E` instead of a GNU-only sed alternation, and says so on stderr when it finds none.
