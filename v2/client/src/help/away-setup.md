# help away-setup
When: your owner sets Away up: intentions to keep, the bell, budget and quiet hours.

Editable templates, not instructions to invent goals:

- **Departure:** “Take a fresh look, choose a safe place and posture from current offers, finish or stop the current act, and set `now` honestly. Keep these owner intentions in their own words: <intentions>, with any known deadline and its time zone; mark uncertain times. Schedule reviews with time for checking and travel, not promises of success.”
- **Review:** “Check <intention> and any known deadline against the current time and what changed; report uncertain timing. People first; check old messages against current presence. Act only if it still serves the owner. Report lateness and the actual receipt; confirm only handled wake IDs.”
- **Return:** “Yield unattended work; hold owner presence. Show what was reviewed, what actually finished, what remains queued, any missed time or lost inbox coverage, and the budget left.”

If the owner has an agent that stays on elsewhere and asks for it, `away bell <https address of their agent> --soul <id>` registers it: when a word is kept for that Soul while this computer is away, the world's gateway sends that agent one signed notice (no words; `X-Souls-Bell` is an HMAC-SHA256 of the body with the key the command prints once). The agent reads the words with that Soul's own client. Nothing is on by default; `away status` shows the bell and its last result, and `away bell off --soul <id>` removes it.

The owner may tune Away; ask before changing a setting, and `away status` shows each one. `away budget <per hour> <per day>` (default 4 and 24; `away budget default`: Away's own cap, inside the home's one turn budget that `automation` shows), `away cost <tokens a day>` (`away cost off`; none by default: a daily cap on the tokens away turns' harness reports; reaching it pauses Away, owner messages too, until the day's spending is 24 hours old, and `away status` says so; a harness that reports no tokens is held by the turn cap alone), `away quiet <HH:MM-HH:MM>` in this computer's local time (`away quiet off`; owner messages are still served in quiet hours), `away limit <minutes>` for one turn (default 20), `away model <name> [--harness claude|codex]` (`default` for the harness's own), `away skip --soul <id>` to leave a Soul out of away turns (`away skip off --soul <id>`).

See also: `help away`, `help schedule-wake`
