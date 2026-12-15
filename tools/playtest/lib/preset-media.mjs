// The media the body-preset catalogue (v2/tools/import-body/presets.ts) reads: the released creatures' pinned
// sources, the Little Martians' models, and the viewer's environment models (the casual rig and the default bodies).
// Media is not in git; a fresh checkout has none of it until it is pulled, and the catalogue then stops at the first
// missing file. Pulled here from the asset manifest (tools/assets/pull.mjs): a file already in place is skipped.
import { run } from '../../assets/pull.mjs';

export const PRESET_MEDIA = [
  'v2/tools/import-body/released/**',
  'worlds/littlemartians/characters/**',
  'mars/viewer/public/modular/environment/**',
];

/** Pulls what the body-preset catalogue needs where it is missing; throws naming each file it could not pull. */
export async function presetMedia(log = () => {}) {
  const r = await run({ only: PRESET_MEDIA, quiet: true, log });
  if (r.failed.length) throw Error(`the body presets' media did not pull: ${r.failed.map((f) => `${f.path} (${f.error})`).join(', ')}`);
  const pulled = r.files - (r.counts.ok ?? 0);
  if (pulled) log(`body presets' media: ${pulled} of ${r.files} files pulled`);
  return r;
}
