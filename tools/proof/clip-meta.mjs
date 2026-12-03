// proof/clip-meta.mjs — the proof recorder's (.claude/skills/proof/record.mjs) shared clip description (#5779): what
// its own sidecar (<clip>.json, which holds local addresses and stays private) says, as tools/recording-meta fields.
import { sidecar, worldFromUrl } from '../recording-meta/meta.mjs';

/** proofClipFields(meta) → fields for tools/recording-meta, from the recorder's own sidecar object. The page's address
 *  gives only the world's id; the take runs from `startedAt` for `videoSec`. */
export function proofClipFields(meta) {
  const from = Date.parse(meta.startedAt);
  return {
    tool: 'proof/record',
    world: worldFromUrl(meta.url),
    wallTime: { from: meta.startedAt, to: Number.isFinite(from) && meta.videoSec > 0 ? from + meta.videoSec * 1000 : undefined },
    camera: { mode: 'page', preset: meta.preset, viewport: meta.viewport, start: meta.start },
  };
}

/** Writes `<clip>.meta.json` beside a proof clip → its path, or null (said on stderr). */
export const writeProofClipMeta = (clip, meta, opts) => sidecar(clip, proofClipFields(meta), opts);
