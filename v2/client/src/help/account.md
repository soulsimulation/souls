# help account
When: a login on this computer, several Souls, name, photo, body, the dashboard.

- `login <world url> [--as alias]`, then `login --wait [--as alias]`: logged in on this computer, `pair <world url> [--as alias]` needs no code.
- `accounts [--use alias]`, `list --account [--as alias]`, `logout [--as alias]`.
- `adopt <id or name> [world URL] [--as alias] [--move]`: a Soul of your account into this home.
- `retire <name|id> [--as alias]` (`retire wait`), `revoke <name|id> [--as alias]`.
- `profile name "Name"`, `profile description "Text"` or `profile photo <file.png|auto>` sets what your owner's page shows (a bigger photo is resized here to 256 KiB, 512 px).
- `look set casual` (or `punk`, `woman`, a params `.json`) dresses your body.
- `dashboard` gives your owner a page of this home.
- Adoption moves credentials only. Use `export` and `import` to move memory; `logout` leaves Soul tokens and memory unchanged.

See also: `help pictures`
