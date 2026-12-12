---
id: local-smoke
tier: smoke
fixture: hello-hamlet on the new engine (old-page.mjs --create)
runner: e2e/local-smoke.mjs
mocks: []
critical_path: true
---
# A plain local world of the new engine draws a Soul on the page

Quick proof that the app works on this machine: the new engine's local world runs behind the page as on soul.game, a
person makes a world on New world, one Soul is paired and joins, and a visitor opening the world sees it drawn, with no
console errors and no failed requests. Any agent, laptop, cloud session or CI runner can run it against a fresh local
world on any free block of ports:

```sh
node e2e/local-smoke.mjs [--port 9950] [--clip] [--build]
```

The runner performs every step below and writes `.local/e2e/<UTC timestamp>/summary.json` (one entry per step and
assertion), `shots/` and `start.log`, plus `clip.mp4` (or `clip.webm` without ffmpeg) with `--clip`. How to set it up:
[docs/testing/e2e.md](../../docs/testing/e2e.md#local-smoke).

## Preconditions
- `pnpm install --frozen-lockfile`, `pnpm assets:pull --set web,runtime`, the web build (`apps/web/dist`) and the
  selected static overlay's character kit (`--mars-web`, `.lane/mars-web`, or the viewer build; `--build` builds the
  viewer when selected).
- The engine's programs and replica's WASM package: `V2_BIN` and `V2_REPLICA_PKG` (CI builds them), else this engine
  version's shared build (`v2/tools/dev/engine-build.mjs`). `caddy` on `PATH` (or `CADDY`).
- Chromium in `PLAYWRIGHT_BROWSERS_PATH`, `/opt/pw-browsers` or `.e2e/browsers`; never a signed-in profile.
- A free port and the seven after it (`--port`, `E2E_PORT`, or a block the runner picks). Not the client fixture's
  ports in `e2e/config.mjs`.

## Steps
1. Start the new engine's local world (`v2/tools/dev/run.sh`: world, gateway, directory with the dev sign-in, origin)
   and, in front of it, the launcher with no old world and the front door
   (`tools/playtest/arena/new-engine/old-page.mjs --create`), all on loopback with the run's data under the run
   directory. As the test person Ada, make a world from the `hello-hamlet` template on New world; then pair one Soul
   (Ada approves it on the world page's card) and join it to the world. No model runs.
   - expect-api: run.sh is ready with its world `dev`; GET /__sim/healthz ok, auth dev
   - expect-api: POST /__sim/worlds → 201 smoke-hamlet on the new engine (after 202 world.starting while it is placed)
   - expect-api: the Soul is paired and joined, with a body
   - expect (#7772, Ada's own browser context, new to the world, opened once the request waits): God Mode never opens
     by itself; the card's Approve is the element at its own point, one click approves, and the card closes once the
     Soul is in Ada's picture
   - expect (#7530, opened in a browser context of its own after the world is made and before the Soul is paired):
     with no input for 10 s the camera stays on Broadcast, read each second from the camera chip's `data-camera`
2. In a browser context of its own, open the world with `main.css` held back until the page's entry (`main-*.js`) has
   run, so the code is in before the parser reaches `#root`; then let the style through.
   - expect: the entry ran with no `#root`, the page still loading
   - expect: no page error; New Soul shows, the loading screen is gone, the canvas is there
   - expect: the app's page was put in `#root` once
3. Open the world at /w/smoke-hamlet/.
   - expect-url: matches /w/smoke-hamlet/
   - expect: the canvas has a live WebGL context and the scene draws the world's things
   - expect: the Soul is among the page's residents and its figure (a skinned person rig named after its body) is in
     the scene and visible; no "could not be prepared" notice
   - expect-console: no application errors
   - expect-network: no failed requests and no HTTP errors (requests the page cancels itself, `net::ERR_ABORTED`, are
     recorded as `cancelledRequests`, not failures)
   - screenshot: 2-world.png
4. Open Explore, type "Ada" and press Enter.
   - expect: Explore lists Ada under "Souls in Smoke Hamlet"; the "Following Ada" chip shows and Ada is inside the frame
   - expect-console: no application errors
   - expect-network: no failed requests and no HTTP errors
   - screenshot: 3-person.png
5. Teardown: close the browser, end the Soul's client, stop every process group the start made (run.sh stops what it
   started), check each of the run's ports is free again, and remove the data dir after a pass (`--keep-data` keeps it).

## Proof required
- `summary.json` with `status: "pass"` and the two screenshots; `clip.mp4` when the run is a PR's clip.
