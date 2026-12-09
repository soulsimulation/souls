---
type: internal
---
The web leg of `ci` now runs the page's CPU check scripts in `apps/web/test` (`tools/test-harness/web-checks.json`), and a check script that no job runs fails `ci` unless it names the issue that will run it.
