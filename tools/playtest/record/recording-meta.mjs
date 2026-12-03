// record/recording-meta.mjs — a playtest camera's recording described in the shared format (#5779). The observer
// (observer/browser.mjs writeRecording) writes <camera>.webm.json, its own record; this adds <camera>.webm.meta.json.
import { sidecar, worldFromUrl } from '../../recording-meta/meta.mjs';

/** playtestRecordingFields(meta, o) → fields for tools/recording-meta, from the observer's recording record (`meta`)
 *  and the camera's options (`o`: base, kind, viewport). The world's clock is read once, as the camera opens. */
export function playtestRecordingFields(meta, o) {
  return {
    tool: 'playtest/observer',
    world: worldFromUrl(o.base),
    worldTime: meta.worldTime?.clock != null ? { from: meta.worldTime.clock } : undefined,
    wallTime: { from: meta.startedAt ?? meta.openedAt, to: meta.closedAt },
    camera: { mode: o.kind ?? 'wide', viewport: o.viewport, recorded: meta.encoding?.size, start: meta.start },
  };
}

/** Writes `<recording>.meta.json` → its path, or null (said on stderr). */
export const writePlaytestRecordingMeta = (file, meta, o, opts) => sidecar(file, playtestRecordingFields(meta, o), opts);
