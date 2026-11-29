# What a world's memory is, by owner (throwaway, Memory M4, #5484)

Measurement code for one task; never merged as it is. Farm box only, never production.

- `worldd` built with `--features m4-count`: exact allocator counters, one line per start-up stage
  (`m4 <stage> in_use_B= peak_since_B= blocks= rss_anon_kB=`).
- `worldd` built with `--features m4-dhat` and `CARGO_PROFILE_RELEASE_DEBUG=1`: a heap profile (dhat) written
  `$M4_SETTLE` seconds after the world listens. About 100 times slower; an Eden-content world needs
  `SETTLE=420` to come to rest. The watchdog's hard limit is lifted in this build.
- `run.sh <count|dhat> <world> <facts> <label>` seeds a world with no Souls, serves it, and prints memory by map
  (`smaps.py`), threads and the stage lines.
- `owners.py <profile> eb --rules owners.txt` gives bytes in use at the end by owner; `gb` gives the peak.
  `stacks.py <profile> eb 40 10` lists the largest stacks.
