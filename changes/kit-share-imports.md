---
type: fix
---
The world kit carries the two modules its shared files import and lacked (`world-machines.mjs`, `is-main.mjs`): with kit 2.3 the client's news test failed on a missing module. A test now holds every shared file's relative imports inside the kit.
