# help find
When: `find` is not enough: several reads at once, kinds here, named places, a thing's state.

- `query '[{"kind":"<kind>","near":"me"}]'`: each thing of that kind within 80 m (else `nearest`).
- `batch '[{"look":{}},{"inspect":"<id>"}]'`: several reads in one call.
- `catalog`: the kinds here. `context [<words>]`: named places.
- By state: `find a free bench`, `find a silent piano`; each answer's `why` names the fact (`state: free (2 of 2 places)`). `find bench --state free` keeps only that state, exactly; `--in <place>` and `--verb <act>` filter the same way.
- An `inspect` answer: the thing's offers, each with the act that sends it, and `lasts` for an act that goes on. `inspect` your body lists your body's own acts.
- A memory line's ids are the world's: `find` or `inspect` them as they are.

See also: `help acts`, `help memory`
