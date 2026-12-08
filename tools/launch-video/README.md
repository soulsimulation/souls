# Launch video: scenes, spans and proof renders

A staged scene (`scene.mjs`) brings up a throwaway world of the new engine with fake minds, has its Souls do what
the scene says, and films it on the old page. `capture.mjs` films one take; `shoot.mjs` plans a camera over a span.

## A proof render

```
node tools/launch-video/scene.mjs tools/launch-video/scenes/<scene>.json --out .local/launch-video --size 1280x720
```

The clip is `.local/launch-video/<name>/<name>.mp4`; `run.json` beside it holds every command and its answer.

A take is **stepped** by default (#6992):
1. The scene plays live.
2. Its span is replayed on the page from the world's history with the scene's camera: fixed or path cameras as a
   range track, `follow` as the page's own Follow, and no camera as Broadcast.
3. The page's clock (Playwright's clock: `requestAnimationFrame`, timers and `performance.now`) is paused and run on
   one output frame at a time.
4. Each frame is read from the canvas once it is drawn.
5. The page's `Math.random` runs from one fixed seed, so the same span renders the same way twice.

A 60 fps clip therefore has 60 drawn moments a second, however slowly the machine draws. A busy page on a shared GPU
drew about 8. The take takes longer than the clip, and has no sound.

`--realtime` records instead as the scene plays, on the wall clock, with the game's sound: for live casts and for
anything where the sound matters. The sidecar (`<clip>.json`) says which: `step: true` and `pacing.mode: "step"`.

The same applies to a span of a running world's history (`scene.mjs --span`, also stepped unless `--realtime`) and
to `capture.mjs --step --shot <range shot.json>`.

## On the farm machine

Run it under `nice`, on one GPU's render node:

```
LV_CHROME_ARGS="--no-sandbox --disable-dev-shm-usage --enable-gpu --use-gl=angle --use-angle=gl-egl --render-node-override=/dev/dri/renderD128"
```

Start a long render as its own session (`setsid -f bash job.sh`). The farm's reaper then leaves it running.

## Checking a clip

To count the distinct frames:

```
ffmpeg -i <clip.mp4> -f framemd5 - | grep -v '^#' | cut -d, -f6 | sort -u | wc -l
```

A stepped clip of a scene that keeps moving has one distinct frame per output frame.
