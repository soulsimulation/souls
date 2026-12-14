// What the open ground can be made of (#8148): one list, `content/ground/palettes.json`, that the engine checks a
// creator's set by (`replica::ground_palette`), the page colours the ground by (apps/web gen-mesh/ground-palette.ts)
// and the creator client offers (`ground --palette`, from the kit's copy, `tools/kit/pack.mjs` SHARE).
import list from '../../../content/ground/palettes.json' with { type: 'json' };

/** The ground palettes, as `state.ground.palette` names them (field 103 holds `souls:<palette>`). */
export const GROUND_PALETTES: readonly string[] = list;
