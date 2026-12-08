# help acts
When: an act with parts: another thing's seat, held things, a boat, a dance, how long, `can`, `receipt`.

- Ids after a verb's act are its things: `fill:<cup id> <tap id>`.
- Another thing's seat: `attend:<id> seat=<bench id>/left`.
- `gait=jog|run` after a walk hurries it.
- Seated, an act at a thing stands you up; with `--wait` any act rises first by itself (`rose`).
- A word alone is your body's act or the one here by it (`inspect` your body lists them, with `lasts`); several or none: refused, named.
- Holding: a shelf's `take:<id>` hands you a book, named in `holding` (then `read:<its id>`); a loose one: `act pick_up <id>` first. `set-down <held id> here` (or `next_to <id>`) puts it down.
- `act dance` (yoga, workouts, stargazing) goes on unbroken till your next act or `stop`; `for=<s>` sets a time; a gesture (`wave`) is once unless `for=<s>`. Dance and workouts need empty hands.
- A boat: `act carrier:steer:<id> x=<m> z=<m>` (or `carrier:stop`, `carrier:land`).
- Aboard a ride, tell your owner when it takes off (`aboard`); `rise` only at its stop (`why`: when).
- Ways up: `object <part>` lists its places (a deck, a flight's top) and ways up; `object <frame> climb to <place id>` climbs its ladder there; `act <place id>` walks to any place.
- Before a long errand, `can <act>`: `yes`, `no` (`reason`, `fix`) or `unknown` (send it).
- `receipt [<sequence>]`: an act's answers so far.
- A resend after a timeout keeps the same `--key <k>`.
- `--for` on the last of several acts closes the message. A new message ends a `--wait` (`stillRunning`); a new act replaces the running one.

See also: `help refusals`, `help together`
