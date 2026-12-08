# Read what a world costs

Engine v2 O11 (#2721). Dollars per world per day, by part: processor, memory, local disk, stored bytes, uploads and
bytes served. Code and the one unit-price file: `v2/tools/ops/cost/`.

## How it is worked out

- **Cost is use times a unit price.** Every unit price is in `v2/tools/ops/cost/prices.json`, each with its date and
  its source (a test refuses one without). When a price moves, change it there with the new date and source.
- **The machine is rented at a fixed price.** Its day's price (the month's over 30.44 days, in dollars at the dated
  euro rate) is split by part (`split`: processor 0.5, memory 0.4, local disk 0.1 by default). A part's unit price is
  its share over the machine's size: a core-second, a memory GiB-hour, a local-disk GB-hour. Each world is charged
  what it used. What no world used is the line **unused**, priced from the machine's size less the worlds' use; the
  gateway, the origin and the system count there too. The worlds plus "unused" equal the machine's price; the page
  says how far apart they are, and `page` exits 1 past 1 %.
- **Stored bytes, uploads and bytes served** are priced per unit (object storage, its write fee, traffic).
- **A part with no meter reads "not metered"**, never $0.00. Stored bytes and uploads read so until V3 (history to the
  object store) meters them. A world's total then ends "+ not metered".

The machine's size in `prices.json` (`machine`) is the production machine's, from its `v2/tools/ops/machine-facts.sh`
line of 18 Nov 2026. Its price is an example: replace it with the invoice, with its date, before reading the figures
as a bill. While `machine.source` begins "Example price", the watcher's daily line says "(example price)" beside each
world's dollars; put the invoice's price, its date and "the owner's invoice" as its source, and the words go.

## Run the meter

On the world machine the install runs it (#6588): `souls-cost.timer` starts `souls-cost.service` each minute, one
`sample` of `/usr/local/lib/souls/ops/cost/cost.mjs` as the user `souls`, in the slice. The install's apply enables
and starts the timer (`v2/tools/ops/install.sh`, beside the alarm daemon), and its plan names both units. Each release
puts the meter with the ops scripts. `systemctl list-timers souls-cost.timer` shows when it last ran and runs next;
each run logs `sampled <worlds>` and how it read the disk (`journalctl -u souls-cost.service`). Elsewhere (a laptop, a test machine), as the user that
owns `$WORLDS_ROOT`, a loop does the same:

```sh
node v2/tools/ops/cost/cost.mjs run /var/lib/souls/worlds 60
```

Each sample appends one line per world to `$WORLDS_ROOT/health/cost/<UTC day>.jsonl`:

- **processor and memory** of the world's process (`worldd@<world>`'s MainPID), read from `/proc`. A world with no
  process (stopped by hand, or asleep once O2 exists) uses neither, and costs only its folder on the disk.
- **local disk**: the bytes under `$WORLDS_ROOT/worlds/<world>` (`du`). When measuring every world's folder takes
  over 10 s, the next samples carry that measure and measure again every tenth minute, and the run says so (`disk
  carried from <time>`); the last measure is kept in `health/cost/disk.json`. A sample must end well inside its minute
  (the unit gives it 50 s).
- **bytes served**: the origin's counters. Start the origin with `ORIGIN_STATS=$WORLDS_ROOT/health/origin-stats.json`
  and it writes the bytes it has served by the stream path's first segment, the world's name, every 10 s. Without
  the file, bytes served read "not metered".

## In the daily line

The watcher's look (`v2/tools/ops/watch/look.mjs`) carries each world's dollars for yesterday, the UTC day before the
look (`cost_usd_day`), priced from that day's file by the meter's own code; with no day file, or a world not in it, it
is `null` and the daily line reads "not metered", never $0.00. The daily line's dollars are the world's metered parts;
the page below has the parts, "unused" and the machine.

## Read the page

```sh
bash v2/tools/ops/world-cost.sh <world>   # one world's row today so far, the unused share and the machine
```

`node v2/tools/ops/cost/cost.mjs page /var/lib/souls/worlds [<UTC day>]` is the whole table, for today or a whole day.
It prints the table and writes it to `$WORLDS_ROOT/health/cost.html`, mode 0600: the machine's owner reads it (copy
it off the machine to open it); nothing serves it. One row per world, then "unused", then the machine. A cell under a
cent reads "under $0.01".
