# Viewer cache

Engine v2 V2 (#2711). How the viewer's stream (V1, `replica::stream`, written by `worldd::view_out`) reaches readers
through caches: the origin, the headers it sends, what a cache in front of it must do, the tools that measure it, and
the question for a CDN. Code: `v2/tools/origin/` (the origin, a stand-in cache node, the header test) and
`v2/tools/readers/` (the reader tool, the check through a cache, the local pilot). The CDN itself, its terms and its
price are the owner's (C4 on #2636).

## The origin

1. **A plain file server over the stream writer's directory**, apart from the world process: `node
   v2/tools/origin/origin.mjs <dir> [port] [host]`. The world writes files (whole, then renamed); the origin only reads
   them. A world that stops or restarts never stops the origin, and an origin under load never slows the world.
   Every request for one immutable file shares one buffer of it (the newest 64 MB stay held, `ORIGIN_CACHE_MB`, each
   counted as its bytes and 1 KB, about what keeping it costs, so tiny and empty files have a limit too), so
   a join wave all asking for a 9 MB baseline costs the origin one copy, not one per request (#4018). Each request
   still checks the file on disk; the pointer is read afresh every time. A body goes out 256 KB at a time, and a
   reader that takes nothing for 20 s is let go (its connection closed, counted as `stalled`; the page starts again
   from the newest baseline), so a stalled viewer never holds a socket and an old baseline for as long as it stays
   connected. A slow reader that keeps taking bytes is never let go. With compression (item 2): a stalled reader of
   an encoded copy pins only that copy (about 1.1 MB for Eden's 9 MB baseline), a 206 pins the whole decoded buffer
   for up to the 20 s, and the encoded copies add at most about 0.32 times the held bytes a process when readers ask
   for both br and gzip.
   **Several processes share its port** (Linux, Node 22.12 or later: `listen({ reusePort })`), so the kernel spreads
   viewers' connections across them and no process sits in their path; one thread saturated near 1,000 viewers
   (#4018). `ORIGIN_PROCESSES` sets how many; the default is the host's cores less `ORIGIN_RESERVE_CORES` (2, what
   the worlds and gateway need at goal load, [machines](machines.md)): 6 on the 8-core production host. Elsewhere
   the default is 1. The process started by the unit only starts them and starts again, a second later, any that
   ends, while the others serve. Each holds its own buffers (`ORIGIN_CACHE_MB`, 32 a process when there are
   several). `ORIGIN_STATS` gets `bytes` summed over the processes and `processes`, one row each: pid, requests by
   kind, readers let go (`stalled`), disk reads, bytes, processor seconds, resident bytes and restarts.
2. **These answers, and nothing else:**

   | Request | Status | `Cache-Control` |
   |---|---|---|
   | A part (`<stream>/<n>`) or a bundle's header (`…/headers/<hash>`) | 200 | `public, max-age=31536000, immutable, no-transform` |
   | A part's words (`<stream>/<n>.text`, a generation's `baseline.text`): written again whole when a person's words are removed (W7, `worldd remove-words`) | 200 | `public, max-age=60, no-transform` |
   | Joined parts (`…/g/<generation>/<from>-<to>.parts`, item 6) | 200 | `public, max-age=31536000, immutable, no-transform` |
   | Joined words (`…/g/<generation>/<from>-<to>.words`, item 6) | 200 | `public, max-age=60, no-transform` |
   | The pointer (`<stream>/pointer`) | 200 | `public, max-age=1, no-transform` |
   | A world's history object rewritten in place: `history/everyone/events/…`, `history/everyone/counts/…`, `bundles/<day>/index`, an open bundle `bundles/<day>/<start>` | 200, or 304 when `If-None-Match` names its ETag | `public, no-cache, no-transform` |
   | A sealed bundle (`bundles/<day>/<start>-<sha256>`) or a world's history `header` | 200 | `public, max-age=31536000, immutable, no-transform` |
   | One valid `Range` on an immutable file (a crossing reader asks for a baseline's first 16 bytes) | 206, those bytes of the decoded file, never encoded | `public, max-age=31536000, immutable, no-transform` |
   | A `Range` that starts past the end of an immutable file | 416, `Content-Range: bytes */<size>` | `no-store` |
   | Anything not there, a temporary file (`*.tmp`), a URL with a query string, a path outside the directory | 404 | `no-store` |

   Every 200 and 206 is `application/octet-stream` with an `ETag`: but for joined objects (item 6), the SHA-256 of its decoded bytes, in hex, strong
   on the bytes as they are. An immutable file of 16 KiB or more that packs well (a generation's `baseline`, 8.97 MB
   on Eden: 1.11 MB as brotli, 1.83 MB as gzip) goes `Content-Encoding: br`, else `gzip`, to a reader whose
   `Accept-Encoding` takes it, with `Vary: Accept-Encoding` and the same hash as a weak tag (`W/"<hash>"`: a strong
   tag names one representation's bytes, RFC 9110 8.8.3). It is compressed once a process and held with its buffer.
   An invalid range (first after last) or more than one is ignored: the whole file, 200.
3. **The pointer's max-age is half a period, rounded up to a whole second.** `max-age` takes whole seconds
   (RFC 9111), and half of V1's 0.5 s period rounds down to 0, which would send every pointer read to the origin. One
   second is the shortest that keeps the origin's pointer reads per cache node at about one a second whatever the
   readers. The cost is up to one second of extra lateness in what only the pointer says: quiet time, the anchor, a new
   generation, and the parts for a reader that waits to be told of them (the pilot's readers below). The page does not
   wait for it while parts come (item 4). A period of 2 s or more gets `max-age` of half of it.
4. **The page asks for the next part when it is due, and now and then a moment too early** (#8089,
   `apps/web/src/v2-engine/source/part-ask.ts`). In a moving world it asks for part N+1 by its number, at the end of
   that part's half second plus a lag it learns, and reads the pointer about once a second beside that. The 404 to an
   early ask is `no-store`: no cache may keep it, and every early ask reaches the origin. So the lag settles where
   about one ask in thirty is early, a part gets at most five asks (60, 120, 240 and 480 ms apart, each varied by a
   fifth), and after them the page waits for the pointer. A still world, one whose pointer
   says quiet for the whole of the next half second, gets none. **Each time a world stops moving
   every viewer asks for a part that is not written: up to five requests each, within about a second, all at the
   origin** (1,000 viewers: up to 5,000).
   **At a new generation the page reads the pointer from the site's own origin, past the cache** (#8096). The pointer
   says how many parts the generation before had (`legacyNext`). When the next part's number is that count, the page
   asks the origin for the pointer instead of the part, at a random moment in the 200 ms that end a quarter second
   before the part is due: one request a viewer, at most four more, spread, while it still names the old generation
   (1,000 viewers: about 1,000 a change, some two minutes apart; it was up to 5,000). In a world's first generation
   no pointer gives a count, and the page takes the writer's 240 (`GENERATION_PARTS`); a wrong guess costs one read. No
   part is asked for while the origin is read, so it has one second, and it is read nowhere else: a part that is only
   late is asked for again, and a generation that ends at another count is found by the cache's pointer. A line too slow
   for one ask at a time goes back to the pointer for 4 s, then 8, 16 and 30 while it stays slow. A cache that does keep a 404 hides
   that part from its readers for as long: the page then stops asking ahead until it is loaded again, and counts it
   (`askFallbacks`). The words of a part got this way may not be there yet: their 404 is final only once the pointer
   names the part. `?ask=pointer` on a world's page keeps to the parts the pointer names, as the pilot's readers do.
   **What a page cannot play it does not ask for over and over** (#8808). A part it refuses: it takes the generation's
   baseline and parts once more, at a random moment in the next 4 s, since every viewer of the world meets that part at once; refused again, it reads the pointer alone, ever less often (up to 10 s apart), until the
   next generation. A baseline in a format it does not know: it takes the first bytes only, reloads, then waits the same way.
5. **No query strings.** A query string would multiply a cache's keys; the origin answers it with a 404.
6. **Joined parts and words, for a page that joins (#5239).** A page that has just put a generation's baseline in place
   reads that generation's parts and words in a few joined objects, which the origin makes of the generation's own
   files (the writer writes nothing more). One is each file in number order, as its length (4 bytes, big-endian) and
   its bytes. The page's side, and what it asks for, is `apps/web/src/v2-engine/source/joined.ts`.
   - **Every page asks for the same few.** Parts come in blocks of 128 from 0, words in blocks of 1,024. The last block
     ends at a **cut-off**: the newest part, rounded down to a whole group of 4 (2 s of a busy world). The 0 to 3 parts
     after it are read on their own, at the names live pages read, so a join is no less fresh. With fewer than 8 parts
     nothing is joined. Any other range is a 404, so no one can make up endless names.
   - **A name always means the same files.** A later cut-off has another name. An object is never sent, nor kept by a
     cache, until all its files are there (a `no-store` 404 before that): its parts, and for joined words every words
     file too. Each part has one, but the writer names a part **before** its words, and both before the pointer, and
     files being pruned go in any order. So a part that is there does not say that its words are. A page asks only for
     what the pointer names. As now, only removing or restoring words changes what joined words say, and each cache
     keeps them for at most a minute.
   - **Reads a cold join makes:** the pointer twice, the header, the baseline and its words, one for each block of 128
     parts, one for each block of 1,024 parts' words, and the 0 to 3 parts after the cut-off. That is at most 10 for 128
     parts, 11 for 256 and 13 for 512, **and more after that**. At 2 parts a second 512 parts take 4 min 16 s. A new
     baseline is due after 240 parts (2 minutes), and a generation grows past that only while the writer still has
     something open. Reads for words of the parts after the cut-off (only when one names words the page lacks), and for
     parts written meanwhile, are extra.
   - **Sent straight from the files.** Nothing is built, packed, kept or written for a joined object. Each answer reads
     its files in order through one buffer of at most 16 KB, filled again only once the connection has taken what it
     holds. So an answer holds that one buffer however large its object is, many worlds joining at once hold one each,
     and none is turned away for being busy. A joined object is never compressed: it is its files' bytes, plus 4 bytes
     a file (a part under 16 KiB is sent as it is on its own too). A cache in front keeps each as its header says, so
     the origin sends it about once for each cache location.
   - **A file that goes, or is not the one looked up, while an answer is sent** cuts the answer short of its
     `Content-Length`. A cache doesn't keep it, and the page reads the parts still missing on their own.
   - **Joined words** are read from their files for every request, so removed words leave a joined object as soon as
     they leave their own file. An ETag says which files an object holds (inode, size, modification time), not their
     bytes. `ORIGIN_STATS` has `joined` for each process: how many were `sent` whole or `cut` short, and how many are
     `sending` now and at most.
   - **What goes wrong costs reads, never parts.** Each part is played as it comes and checked as any part is. After 5 s
     with nothing more, or if an object is missing, refused or not what it says, only the parts still missing are read
     on their own. Wrong bytes the player refuses stop the page using joined objects until it is loaded again. An older
     origin's 404 does the same, and an older page asks for none of this.

`v2/tools/origin/origin.test.mjs` asserts the table (CI's `v2` job, step `origin-headers`).

### A world on another machine

Each machine runs its own origin over its own disk. When a world's route names another machine of the machines list
([machines](machines.md#the-machines-list)), the front origin passes a read of that world's stream or history path to
that machine's origin and returns the answer as it came: status, body, `Cache-Control`, `ETag`, `Content-Range`,
`Content-Encoding` and `Vary`. Nothing is kept on the way, so a cache in front keeps each file exactly as long as the
machine that wrote it says, and the table above holds for every world wherever it runs. Of the request, only
`Accept-Encoding`, `Range`, `If-None-Match` and `If-Range` go on; the upstream is the listed machine's address and
nothing a request carries can change it. A machine that does not answer within 5 s is a `502`
(`machine-unreachable`, `no-store`); worlds on this machine are still read from disk. The front origin counts what it
passed, what failed and what it refused (`passed`, `passFailed`, `passRefused` in its figures). With no machines list
nothing is passed.

The path is matched as the other origin will read it: decoded once, dot segments resolved. A path under such a world's
prefix that was not written plainly (a dot segment, `%2e`, a backslash, an empty segment, a control character) is a
`400` (`world-route-path`); what goes on is the plain path with each segment encoded again, so nothing outside the
routed prefix can be asked of the other machine. An archived world's path there is a `410`; and while the machines list
is refused, the path of a world that names a machine is a `503` (`machines-unconfigured`), never this disk's file.
`v2/tools/origin/machines.test.mjs` asserts this; `v2/tools/ops/tests/two-machines.sh` runs it with two served worlds.

## Checkpoint continuity

Checkpoint-backed public streams use the explicit generation/baseline extension in `replica::stream` (#3639).
The pointer selects immutable `g/<baseline digest>/baseline`, `baseline.text` and numbered part/text files. These
files use the same immutable cache treatment as earlier parts; old numbered files and headers remain unchanged.
A public baseline preserves the actual pinned root, authorized local frames, motion, slots and timers. It is
reconciled as a non-advancing snapshot, with no fabricated part timestamp, motion samples or replayed events. An opaque
reference to a private frame supplies no transform: it remains queryable while drawing waits for a real public
frame chain. It never supplies private ancestor records or the world's private arrival ledger.

The canonical producer validates whole durable source parts before publishing public observations beside their
original effects and events. The browser and native reader share the observer implementation. A protocol handoff
drains an open legacy reader to its exact public terminal version and digest before installing the new baseline;
physical record and public-effect cursors are checked independently. Ordinary restarts retain one generation.
Exact source/checkpoint/public objects reach the world's existing private Store before a conditional recovery head
and then the public pointer. A Store-only restore reconstructs those immutable bytes, even when the ordinary
checkpoint has advanced. This private recovery data is outside the origin's exported views; missing or corrupt
required source produces a named refusal instead of a false-ready stream. History archives remain a separate
required release prerequisite (#3634).

Each rollover to a new generation (every 240 parts, #3825) starts a new recovery chain from a seed that holds the
canonical copy and what the writer carries at that place, so a restart reads only the newest generation and its
time does not grow with the world's age (#3833). Chains of generations before the previous one are deleted from the
Store once they closed longer than the grace ago (`SOULS_STREAM_PRUNE_GRACE_S`, 10 minutes), by the stream backup's
own clean-up thread, which tries a refused delete again with back-off and never deletes an object the current chain
names (#4954).

## What a cache in front must do

| Rule | Why | On nginx |
|---|---|---|
| Key on the path, and keep the origin's `Vary: Accept-Encoding` | one entry per part; a baseline's br, gzip and plain copies apart | `proxy_cache_key $uri;` (nginx keeps a variant per `Vary`) |
| Honour the origin's `Cache-Control`; keep no error | a kept 404 hides a part that now exists (Fact 3: Cloudflare keeps a 404 3 min, CloudFront 10 s, Bunny 5 s by default) | the default honours it; `proxy_cache_valid 404 0;` |
| Collapse concurrent misses into one origin request | 2,000 readers asking for a new part at once are one origin request a node | `proxy_cache_lock on;` and, for the pointer's expiry, `proxy_cache_use_stale updating; proxy_cache_background_update on;` |
| Keep extensionless binary files | parts and the pointer have no extension (Fact 3: Cloudflare does not cache them by default; a cache rule must make them eligible) | the default |
| Never recompress or transform | the ETag is the decoded bytes' hash; parts are already packed (Fact 8); the origin encodes a baseline itself | `no-transform` is sent; `gzip off;` |
| Keep connections open | a reader makes about three requests a second | `keepalive` to the origin, HTTP/1.1 or 2 to readers |

**Origin requests per part are at most the number of cache nodes**, not one: each edge location (or nginx machine)
fetches a part once. A CDN with one shield node that fetches for all its edges makes it one. The pointer costs each
node about one origin request a second.

The owner's alternative to a CDN is two or three unmetered machines running nginx with the settings above (Fact 2:
Hetzner's ports). The stand-in below proves the rules, not nginx: nginx was not run here.

## Tools

- **Readers** (`v2/tools/readers/readers.mjs <base URL[,…]> <stream path> <readers> <seconds> [processes]`): each
  reader holds one connection (one TLS connection on `https`), and once a second on its own clock asks for the pointer,
  then every part it names that the reader has not had, in order, starting at the newest when it joins. Every part is
  checksummed (its SHA-256 equals its ETag, and every reader gets the same bytes for a number). Lateness is the time a
  part arrives after the wall time its world-time end fell at (the pointer's anchor); past the page's two-second
  playback delay it counts as late. Prints `readers {json}`.
- **The check** (`v2/tools/readers/check.mjs <base URL> <stream path>`): the headers a reader sees on a part, the
  pointer and a 404 through the cache, and the early ask: part N+1 asked before the pointer names it must be a
  `no-store` 404, and asked again once the pointer names it, through the same address, must arrive whole.
- **The local pilot** (`v2/tools/readers/pilot.mjs <stream-check binary> <work dir> <readers> <seconds> [nodes]
  [processes]`): V1's live world (`stream-check world`, even load) writes; the origin serves; stand-in cache nodes
  (`v2/tools/origin/cache.mjs`: keeps a 200 for its max-age, never keeps `no-store` or an error, collapses concurrent
  misses as `proxy_cache_lock` does) sit in front; the check runs, then the readers.

## The pilot, on a local stand-in

Run of 18 Nov 2026, declared on #2711: V1's world at even load (200 bodies), the origin, two stand-in nodes, 600 s
per arm, one run each, readers in 4 processes, all on one laptop with other work running (timing rows indicative).

| | 200 readers | 2,000 readers |
|---|---|---|
| Parts written and read (every one checksummed: SHA-256 = ETag, one digest per number) | 1,200 | 1,200 |
| Reader requests (pointer + parts); a second per reader | 359,822; 3.00 | 3,597,422; 3.00 |
| Errors, bad checksums, numbers with two digests | 0, 0, 0 | 0, 0, 0 |
| **Origin requests per part, max (mean); bar: at most 2, the nodes** | **2 (1.998)** | **2 (1.998)** |
| Origin pointer requests (about one a second a node) | 1,196 | 1,202 |
| **Origin processor seconds; bar: under 10 % apart** | **0.894** | **0.832** (7 % below) |
| Misses collapsed at the nodes | 180 | 4,634 |
| Lateness after the part's end, p50 / p90 / p99 / max | 1.02 / 1.58 / 1.89 / 2.52 s | 1.01 / 1.57 / 1.91 / 5.18 s |
| Late past the 2 s playback delay | 0.11 % | 0.56 % |
| Body bytes a reader second; header bytes a response | 17,836; 294 | 17,830; 294 |
| The check (headers through node 1; part N+1 early: 404 `no-store`; on time, 1.0 s later: 200, whole) | pass | pass |

Lateness is about one second at the median because the pointer may be one second old and a reader asks once a
second; the tail at 2,000 is this laptop serving 6,000 requests a second to itself. The stand-in shows the rules hold
(origin load flat in readers, nothing kept that should not be); it says nothing about a CDN's own behaviour.

## Fact 1, recomputed from V1's part period

V1 kept the period at 0.5 s, so the request count is Fact 1's: two parts and one pointer a second is 3 requests a
viewer-second (the pilot measured 3.00), 60,000 a second for 20,000 viewers, and 19.4 billion a month for 1.8
million viewer-hours (3 h a day). Quarter-second parts with two pointer reads would double it: 120,000 a second, 39
billion a month.

Bytes: response headers measured 294 bytes, so 0.9 kB a viewer-second, 5.7 TB a month. With Fact 1's 8 to 10 kB/s
of parts that is 58 to 71 TB a month. V1's own test world (200 bodies, 40 motion samples a tick) measured 17.8 kB/s
of parts (8.9 kB a part), which would be 121 TB a month and 3.0 Gbit/s at peak; Fact 10's caveat stands (the real
stream's size is not known until a world of Eden's kind runs on it). The question below uses about 60 to 120 TB.

## The question for the CDN (drafted for the owner to send)

To: the CDN's sales or support. From: the owner (a lane never writes to a vendor).

> We serve live data to web viewers as small immutable binary files: about 5 to 10 kB each, no file extension,
> `Cache-Control: public, max-age=31536000, immutable, no-transform`, and per stream one small pointer file with
> `max-age=1`. A viewer asks for two files and the pointer each second. At our goal of 20,000 concurrent viewers,
> about 3 hours a day, that is 60,000 requests a second at peak (120,000 if we halve the file period), 19 to 39
> billion requests a month and about 60 to 120 TB a month, response headers included.
>
> 1. Is this traffic within your terms on the plan you would suggest, and what would it cost a month, requests and
>    bytes?
> 2. Can errors be left uncached, honouring the origin's `no-store` on a 404?
> 3. Are concurrent misses for one URL collapsed into one origin request, and is there a shield, so a file is fetched
>    from the origin once rather than once per edge location?
> 4. Can extensionless files be cached, with the query string left out of the cache key?
> 5. Will the bytes be served as sent (no recompression), given `no-transform`?
> 6. May we run a load test of 200 and then 2,000 scripted readers for ten minutes each, in a window you agree, and
>    what notice do you need?
> 7. Are response headers billed as bytes?

## The test through a named CDN (the owner's steps)

A3 and A4 wait for C4 (#2636). With a CDN named and its test window given:

1. On a machine the CDN can reach, start a live world and the origin over its files, a fresh origin for each arm (it
   prints its counts when stopped): `v2/target/release/stream-check world <work dir> 700 even` (it prints
   `stream <path>`), and `node v2/tools/origin/origin.mjs <work dir>/www <port> <listen address>`.
2. Point a pull zone at that origin with the rules in "What a cache in front must do": key on the path, errors not
   kept, misses collapsed, the shield on if there is one, extensionless files cached, no transform.
3. From another machine: `node v2/tools/readers/check.mjs https://<CDN address> <stream path>` must print
   `"pass":true` (A4 and the header check).
4. From one or more other machines: `node v2/tools/readers/readers.mjs https://<CDN address> <stream path> 200 600 4`,
   then stop the origin with Ctrl-C and keep its `stats` line; then the same with 2,000 readers on a fresh world and
   origin. A3 holds when `partsDropped` is 0 (a process keeps its counts for the newest 4,096 part paths, so above 0
   the part figures leave some out), `perPartMax` is at most the number of edge locations that served (1 with a
   shield) in both arms and the two `cpuSeconds` differ by under 10 %.
5. Post the table on #2711 in the form of the pilot's. The CDN's name may be published; an account id, an address
   or a machine's name may not.
