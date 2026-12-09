# Recording metadata: a description beside every clip

Every clip a Souls tool records gets `<clip>.meta.json` beside it: one shared format that says what the clip shows,
so anyone can reuse it, credit it or find the moment again (#5779). It is written by
[`tools/recording-meta/meta.mjs`](../../tools/recording-meta/meta.mjs) and is safe to publish: the writer runs the
same checks as `tools/proof/publication.mjs` on the whole description and refuses it (writing nothing, saying why on
stderr) if it holds a personal path, a host, a private address, a local URL or a private name.

A tool's own sidecar (`<clip>.json`: local addresses, page errors, pacing) stays as it was and stays private.

## The format

| Field | What it holds | When |
| --- | --- | --- |
| `schema` | `souls-recording-meta/1` | always |
| `producer` | `{tool, commit}`: the tool and the repository commit it ran from | always (`commit` outside a checkout: left out) |
| `recording` | `{id}`: the staged recording a clip was filmed or re-shot from (`tools/launch-video/reshoot.mjs`) | staged scenes and re-shoots |
| `world` | `{id}` from the page's address (`/w/<id>/`), or `{template}` for a staged world | when known |
| `place` | `{id, x, z}` | when known |
| `worldTime` | `{from, to, unit}`: world ticks (`unit: tick`) or the world clock as the camera opened | when known |
| `wallTime` | `{from, to}`, UTC | when known |
| `kind` | `live` or `staged` | when the tool knows (staged scenes and the camera reel say `staged`) |
| `camera` | `{mode, …settings}`: the tool's camera mode and the settings that shaped the picture. A take whose shot file names the page's own camera (#6515) says which: `{mode: "follow", body}`, `{mode: "wide", thing}` or `{mode: "wide", at: [x, z]}`, `{mode: "broadcast", seed}`; a Follow whose body was never drawn adds `fallback: "wide"` and `why` | always |
| `width`, `height`, `fps` | read from the produced file with ffprobe: the frames it holds over its length, never the rate asked for | when ffprobe is installed |
| `change`, `author` | the pull request number and the GitHub login, from `RECORDING_CHANGE` and `RECORDING_AUTHOR` | when set |

Unknown fields are left out, never guessed. Page addresses, Soul ids and file paths are never written.

## Which tools write it

| Tool | Clip | Sidecar |
| --- | --- | --- |
| Proof clips (`.claude/skills/proof/record.mjs`, fields in `tools/proof/clip-meta.mjs`) | `<out>.mp4` (or `.webm`) | `<out>.mp4.meta.json` |
| Camera reel (`tools/camera-reel/run.mjs`) | `aligned/<variant>.mp4`, `<scene>.side.mp4` | `….mp4.meta.json` |
| Camera reel montage (`tools/camera-reel/montage.mjs`) | `montage.mp4` | `montage.mp4.meta.json` |
| Staged scenes and spans (`tools/launch-video/capture.mjs`, `scene.mjs`) | `<name>.mp4` | `<name>.mp4.meta.json` |
| Re-shoots (`tools/launch-video/reshoot.mjs`) | `reshoots/<from>-<to>s-<aspect>-<camera>….mp4` | `….mp4.meta.json` |
| Playtest cameras (`tools/playtest/observer/browser.mjs`, fields in `tools/playtest/record/recording-meta.mjs`) | `recordings/<camera>.webm` | `<camera>.webm.meta.json` |
| Stream recordings (`tools/stream/stream.mjs --keep` or `--record`, on `stop`) | `.local/stream-recordings/<OBS name>.mp4` | `<OBS name>.mp4.meta.json` |

## Example

A staged scene's take:

```json
{
 "schema": "souls-recording-meta/1",
 "producer": { "tool": "launch-video/capture", "commit": "79d12f6a665493eaec175e0316ef725001e3d530" },
 "world": { "template": "hello-hamlet" },
 "wallTime": { "from": "2026-12-02T12:00:00.000Z", "to": "2026-12-02T12:00:10.000Z" },
 "kind": "staged",
 "camera": { "mode": "follow", "hour": "12:00" },
 "width": 1080,
 "height": 1350,
 "fps": 60
}
```

## Adding it to a tool

Once the clip file is finished, call `sidecar(clip, fields)` from `tools/recording-meta/meta.mjs` with what the tool
knows: `{tool, world, place, worldTime, wallTime, kind, camera}`. It measures the size and frame rate itself, adds the
commit, and on a refusal prints a warning and returns null, so a clip is never lost to its description. Use
`writeRecordingMeta` instead where a refusal should stop the tool. Test it on a tiny clip from
`tools/recording-meta/test-clip.mjs` (an ffmpeg test pattern, no world or browser), checking the sidecar against
`readBack(clip)`.

## A link to the moment

A link opens a world at a place and, for recorded history, at a time (#5781):

```text
https://soul.game/w/<world>?at=<x>,<z>#t=<world time in µs>
https://soul.game/w/<world>?place=<place id or name>#t=<world time in µs>
```

- `?at=<x>,<z>` points the camera at that spot on the ground. It is the same key as the shot camera's: with `&eye=`
  as well, both are exact 3D points, as `god look` uses them. `?place=` frames a place from Explore's list, by id or
  name.
- `#t=` is the same key as **Link to this moment** in the time panel: world time in µs (a take tick × 50 000). A
  moved world opens its history at that time. Another world opens its last hour there.
- If the page cannot use a value, it opens the world as usual and shows one plain note that can be closed. That
  covers a point off the map, a place the world does not have, a time not reached yet, and a time the world no longer
  keeps.

`placeTimeLink(meta)` in `tools/recording-meta/meta.mjs` builds the link from a sidecar's `world.id`, `place`
(`x`, `z`, or else `id`) and `worldTime.from`. It adds `#t=` only when `unit` is `tick`, and returns null without a
world id. `readPlaceTimeLink(link)` reads a link back.

## Notable moments

A world's notable moments (#5783) are a read-only list made from its public history alone: the objects the origin
already serves to every viewer (`history/` of the world: the day bundle indexes and bundles, keys in
`apps/web/src/v2-engine/history-keys.ts`). Nothing asks the world for them, so they cost its tick nothing.

```sh
node tools/recording-meta/moments.mjs --world <slug> --history <the world's /s/w/<world>/history/ or a history folder> \
  [--site https://soul.game] [--out moments.json]
```

The tool opens each bundle with the replica's `historyTimeline`, reads its nodes with the page's `nodeRec`
(`history-nodes.ts`) and makes the list with `momentsOf` (`apps/web/src/v2-engine/moments.ts`, pure: no DOM, no
worker, no replica). It prints `{world, from, to, moments, read: {objects, bytes, ms}}`; each moment is

```json
{"kind": "gathering", "world": "dev", "place": {"node": "<node id>", "x": 10.7, "z": 11},
 "from": 0, "to": 40000000, "souls": ["<body node id>", "..."], "link": "/w/dev?at=10.7,11#t=0"}
```

`from` and `to` are world time in µs; `x` and `z` are the ground point in world metres; `souls` are the bodies' public
node ids; `link` is the place-and-time link's form (`/w/<world>?at=<x>,<z>#t=<µs>`, [A link to the moment](#a-link-to-the-moment)). Nothing else is in it: no
names, no words, no owner, no memory, no score or label.

| Kind | What happened | Constants (`moments.ts`) |
|---|---|---|
| `gathering` | At least `GATHER_SOULS` bodies within `GATHER_M` of one of them for at least `GATHER_S` world seconds | 3 bodies, 4 m, 30 s |
| `first-meeting` | Two bodies within `MEET_M` of each other for the first time in the history read, for as long as they stay so | 2 m |
| `arrival` | A body appears in the world's public state; bodies there when the read starts have not arrived | — |

The state is looked at once a world second at most (`STEP_US`). A body in a seat is placed at its seat's parent. A
finished build is not a kind yet: no public event or record marks an assembly as done.
