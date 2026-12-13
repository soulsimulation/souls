# Streaming a world to X

A live stream of one world runs on a Mac at an event: Chrome for Testing shows the world in its own window, OBS
captures that window and its sound and sends them to X. Nobody works the OBS window; a script starts, checks and stops it.

## Quick start

Do the one-time setup below once. Then, for each stream, in Terminal on the stream machine:

```sh
# 1. Fetch the tool (any checkout of this repo has it at tools/stream/stream.mjs).
mkdir -p ~/.souls && cd ~/.souls
gh api 'repos/soulsimulation/soulsimulation/contents/tools/stream/stream.mjs' -H 'Accept: application/vnd.github.raw' > stream.mjs

# 2. Rehearse: record a minute to a file, check it, stop. Needs no X key.
node stream.mjs start https://soul.game/w/<world>/ --record
node stream.mjs status        # fps 30, encoder skipped 0, bitrate about 8000 kbps, an audio level
node stream.mjs stop          # prints the recording's path; watch it, then delete it

# 3. Go live (with the Live Studio source set to private first, for a test). --keep also keeps a local recording.
node stream.mjs start https://soul.game/w/<world>/ [--keep]
node stream.mjs status        # as often as you like; "dropped" counts network losses
node stream.mjs stop
```

`<world>` is the world's path on soul.game, for example `eden`. Each X stream ends after 24 h at the latest.

## Stream tool

`tools/stream/stream.mjs` is one dependency-free Node script (Node 22 or later). It runs **on the stream machine**,
so copy that one file there; it needs nothing else from the repo.

### One-time setup on the stream machine

1. Install OBS (tested with 33.0.1 on macOS 26). The tool downloads its own browser (below).
2. In OBS, open **Tools → WebSocket Server Settings**, tick **Enable WebSocket server**, keep port 4455, and set a
   password.
3. In **System Settings → Privacy & Security → Screen & System Audio Recording**, allow OBS.
4. On X, live streaming from software needs a Premium account. In **Creator Studio → Live Studio**, choose
   **New Livestream**, create a source and copy its RTMPS server URL and stream key. A source can be reused for
   later streams; set the broadcast to private for a test. X's guidance (checked November 2026): H.264 Main or High,
   up to 1080p60 at 12 Mbps recommended, keyframe every 3 s, AAC up to 128 kbps, at most 24 h per stream.
5. Put the secrets in a file **outside the repository**, readable only by you, by default `~/.souls/stream.env`:

   ```sh
   OBS_WEBSOCKET_PASSWORD=...
   X_STREAM_SERVER=rtmps://...
   X_STREAM_KEY=...
   ```

   Environment variables of the same names win over the file; `SOULS_STREAM_SECRETS` names another file. The tool
   refuses a secrets file inside the repository and never prints or logs these values (any that would appear in
   a log line is replaced by `***`). OBS keeps the server and key in its own `souls-stream` profile.

### Commands

```sh
node stream.mjs start https://soul.game/w/<world>/            # stream to X
node stream.mjs start https://soul.game/w/<world>/ --keep     # stream to X and keep a local recording of it
node stream.mjs start https://soul.game/w/<world>/ --record   # record to a file instead (a test; needs no X key)
node stream.mjs status
node stream.mjs stop
```

`start`:

- On first run, downloads the stable [Chrome for Testing](https://googlechromelabs.github.io/chrome-for-testing/)
  build into `<state dir>/browser` (about 150 MB) and reads its bundle id from its `Info.plist`
  (`com.google.chrome.for.testing`). Your own Chrome is never used, so nothing you play in it reaches the stream.
- Opens Chrome for Testing by path with its own profile (`<state dir>/chrome`) in an `--app` window on `<world-url>?stream=1`, with
  autoplay allowed and background, occlusion and timer throttling off, and a DevTools port on localhost
  (`SOULS_STREAM_CDP_PORT`, default 9333). It moves the window to the sharpest screen with room and sizes it so the
  page is exactly 1920×1080 device pixels (960×540 on a 2× screen). With no such screen it warns and OBS scales.
- Waits for OBS to answer, launching it if it is not running. It remembers your current OBS profile and scene
  collection, then switches to its own, both named `souls-stream` (reused on every run).
- Sets 1920×1080 at 30 fps and OBS's simple output mode, all over the websocket (`SetProfileParameter` on its own
  profile; the tool never touches OBS's files): Apple's hardware H.264 encoder (`apple_h264`) at 8000 kbps CBR, AAC
  at 128 kbps and 48 kHz, and recordings that reuse the stream encoder. Simple mode fixes the keyframe interval at
  2 s. X recommends 3 s; 2 s works. Recordings are fragmented MP4 (`fragmented_mp4`), in the recording folder
  (see [Recordings](#recordings)).
- Captures that window (`screen_capture`, window mode) with the title bar cropped, and its sound
  (`sck_audio_capture`, application set to Chrome for Testing's bundle id). Every other audio input in the collection
  is muted.
- Starts the stream (or the recording) and checks that OBS reports it active within 5 s; if not (OBS shows a dialog,
  for example about the recording path), `start` fails and says so. With `--keep` it then starts the local
  recording beside the stream; if that does not start within 5 s it warns and the stream goes on. Then it starts the
  watchdog in the background and exits.

`status` prints the output state and elapsed time, OBS's frame rate, frames skipped in rendering and encoding,
frames dropped on the network (streaming only), the bitrate over 3 s, the peak level of the window's sound, and the
page's frame rate from `window.__soulsStream.frames`:

```text
recording: active  elapsed 00:00:51.033  world https://soul.game/w/eden/
obs fps 30.0  render skipped 581/42240  encoder skipped 0/1541
bitrate 8103 kbps  audio -15.1 dBFS peak  cpu 3.4%
page 107.9 frames/s (rAF probe; page has no __soulsStream)
```

With `--keep`, `status` adds a line with the local recording's state and elapsed time.

`stop` stops the watchdog, ends the local recording and the output (printing a recording's path and writing its
metadata file), closes the Chrome window and switches OBS back to your own profile and collection. Switching back
can take about 30 s after an output ends; the tool waits and retries. If `start` failed halfway, `stop` still undoes
what it did.

### Recordings

A `--record` rehearsal and a `--keep` stream each leave one recording, at the stream's size and frame rate
(1920×1080, 30 fps; OBS records with the stream's encoder). The folder is `SOULS_STREAM_RECORD_DIR` if set, else the
repository's ignored `.local/stream-recordings/` when the tool runs from a checkout, else `<state dir>/recordings`.

- **Fragmented MP4.** OBS writes the file in self-contained pieces, so a `stop`, an OBS crash or a power cut all
  leave a file that plays up to its last whole piece. It plays in QuickTime and browsers.
- **Metadata.** On `stop` the tool writes `<clip>.meta.json` beside it
  ([recording metadata](../testing/recording-metadata.md)): `kind: live`, the world's id from its URL (never the
  address), the wall-clock time from when the recording started to `stop`, the camera mode (`page`, the page's own
  camera, unless the URL names one with `?camera=` or `?track=`) and the size and frame rate measured from the file.
  This needs `tools/recording-meta/`, so run the tool from a checkout; a copied `stream.mjs` keeps the recording and
  says it wrote no metadata. After a crash there is no `stop` for that recording, so it has no metadata file.
- The watchdog restarts the stream, or a `--record` recording, as above; it does not restart a `--keep` recording.

### Watchdog

`start` leaves `node stream.mjs watch` running in the background until `stop`. Every 2 s it reads the page's frame
counter over DevTools. It reloads the page in place when the counter has not moved for 10 s (a page that does not
answer counts as stalled), and every 4 h regardless. If the stream (or recording) has been stopped for 5 s and OBS is
not reconnecting it by itself, the watchdog starts it again: at most 3 times (at once, then after 30 s, then after
120 s), because every failed start opens an OBS dialog on the screen. Then it logs that it gave up and stops trying;
the count resets once the output has run for a minute. So stop a stream with `stop`, not with OBS's button.
Each action is a timestamped line in `<state dir>/watch.log`:

```text
2026-11-16T03:21:22.199Z watchdog: warning: the page has no __soulsStream counter; using a requestAnimationFrame probe instead
2026-11-16T03:22:06.294Z watchdog: reload page: page frames stalled for 10 s
2026-11-16T03:23:13.173Z watchdog: restart recording: output stopped or disconnected
```

When the page has no `window.__soulsStream` (soul.game before `?stream=1` shipped), the watchdog counts
`requestAnimationFrame` callbacks it adds to the page itself and logs that warning once.

### Settings

| Variable | Default | What |
| --- | --- | --- |
| `SOULS_STREAM_SECRETS` | `~/.souls/stream.env` | the secrets file |
| `SOULS_STREAM_DIR` | `~/.souls/stream` | state, Chrome for Testing and its profile, `watch.log` |
| `SOULS_STREAM_CDP_PORT` | `9333` | Chrome's DevTools port (localhost only) |
| `SOULS_STREAM_RECORD_DIR` | `.local/stream-recordings/` in a checkout, else `<state dir>/recordings` | where `--record` and `--keep` recordings go (`.mp4`); created if missing |
| `OBS_WEBSOCKET_URL` | OBS on this machine, port 4455 | OBS's websocket |

### OBS 33 faults the tool works around

- **The browser source draws nothing** on macOS 26, so the tool captures a real Chrome window instead.
- **Listing apps for app audio crashes OBS** (`GetInputPropertiesListPropertyItems` on `sck_audio_capture`,
  `application`). The tool never lists them; it sets Chrome for Testing's bundle id directly. Listing windows for the window
  capture is safe; the tool marks its window by giving it a unique title for a moment.
- **OBS freezes for about 30 s after launch** and answers requests with status 207 until it is ready; the tool
  polls.
- **Scene collections cannot be deleted over the websocket**, so the tool reuses one profile and one collection
  named `souls-stream` and clears the scene each run.
- **After a crash**, relaunch OBS on your own collection, not on `souls-stream` (it may hold the source that
  crashed): `open -a OBS --args --collection <yours> --profile <yours> --disable-shutdown-check`.

### Known limits

- Sound is captured by app, so anything else running in Chrome for Testing on the stream machine would be heard too;
  the tool's window is normally the only one.
- soul.game's music starts by itself (Chrome is launched with autoplay allowed), but the world's soundscape waits
  for a click and is muted by default; until the page's stream mode starts it, a stream carries the music only.
- macOS only; one stream per machine.
