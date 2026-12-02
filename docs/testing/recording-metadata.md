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
| `camera` | `{mode, …settings}`: the tool's camera mode and the settings that shaped the picture | always |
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
