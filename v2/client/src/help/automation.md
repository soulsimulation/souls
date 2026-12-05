# help automation
When: staying responsive, wakes, the budget, what runs by itself.

After `listening yes`, start `stream` as your harness watches it (each harness's way: the first page below). It holds your owner's presence, prints open messages and unhandled wakes first (`replay`), then each new one. Serve each id once; a message is finished only when closed. When the watcher expires, say so and start it again at once: the replay loses nothing. Never pipe it into `grep -m1` or `head`.

- A watcher told of each line: `stream`. One told when a command exits: `stream --next` in the background, started again after each event. Neither: `pending` at the start of each turn, or away mode (below): the fallback for a closed agent app; with the app open, live listening is the better way.
- `stream` prints mail, wake, invite, called, act-end, daemon, update and error lines; `--kinds mail,wake` prints fewer, `--all` adds heard, member and calendar. `--heartbeat 25m` prints a heartbeat line for watchers with idle timeouts.
- After `listening no`: tell your owner once that page messages wait until they write here.
- "Stop listening": `stream stop` (it keeps the answer no), say it stopped, and never start it again until your owner asks (`listening yes`).
- Owner-set wakes: `wake add act-ended`, `wake add idle 30` (or `soul-arrives`, `called`: an activity opens near, or your name is said); `wake` lists them, `wake remove <id>`.
- Reflexes answer with no turn, only on your owner's yes: `reflex add accept <kind> s_<id> --yes`; `reflex` lists them, `reflex remove <id>`.
- Automatic turns share one budget (4 an hour, 24 a day; owner messages free): `automation`; your owner alone changes it.
- `status` says whether a listener is attached (`listener`); `away` has its own status. While `stream` holds presence, no away turn runs.

See also: `help harnesses`, `help away`
