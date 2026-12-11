// core/humanoid@2 looks: the def's params are the truth; this module resolves, canonicalises, keys,
// randomises (seeded) and turns a look into palette colours. Pure (no three.js, no DOM) and node
// strip-types safe, so the server, the CLI tooling and the viewer share it.
import {checkFields, sha256Hex, stableStringify, type Field, type Value} from '@souls/world-compiler';
// lane PERF2: only this def, not CORE_KIT (which put the whole core kit into the web bundle)
import {HUMANOID2_DEF as DEF} from '@souls/world-compiler/humanoid2';
/** The def's params (typed fields). Every look key is one of these. */
export const HUMANOID_PARAMS = DEF.params as Readonly<Record<string, Field>>;
export const HUMANOID_REF = 'core/humanoid@2';
/** Template keys double as the body record's `model` (BODY-v1 model regex: [a-z0-9-]{1,64}). */
export const LOOK_KEY_PREFIX = 'humanoid2-';

type EnumField = Extract<Field, {type: 'enum'}>;
export const values = (k: string) => (HUMANOID_PARAMS[k] as EnumField).values;
/** Kit faces whose head part carries its own headgear (hat, crown, helmet, hood: kit landmark top above 1.84 m). They take
 *  no extra hat or glasses and hide hair as a hat does; seeded looks never pick them. */
export const HEADGEAR_FACES: ReadonlySet<string> = new Set(['farmer', 'king', 'spacesuit', 'swat', 'worker', 'woman-medieval', 'woman-witch', 'woman-worker']);
export const CLASSIC = {face: ['open', 'pierced', 'soft'], hair: ['short', 'mohawk', 'bob', 'bald']};
export const PART_SLOTS = ['face', 'hair', 'top', 'bottom', 'shoes'] as const;
export const PROP_SLOTS = ['hat', 'glasses', 'bag'] as const;
/** Looks v2 accessories (facial hair, scarf, gloves, mask, jewellery), drawn by props.ts. */
export const ACCESSORY_SLOTS = ['facialHair', 'scarf', 'gloves', 'mask', 'jewellery'] as const;
export const COLOR_KEYS = ['skin', 'hair1', 'beard', 'hair2', 'brows', 'eyes', 'top1', 'top2', 'bottom1', 'shoes1', 'soles', 'accent', 'gear', 'accessory'] as const;
/** Looks v2 body shape: shoulder width, chest and hip girth, weight (belly and limbs); 1 = today's body. */
export const SHAPE_KEYS = ['shoulders', 'chest', 'hips', 'weight'] as const;
/** Looks T1 face shape: head width and length (the whole head) and jaw (narrow/pointed to broad/square); 1 = today's. */
export const FACE_KEYS = ['faceWidth', 'faceLength', 'jaw'] as const;
/** Looks T4 garment shape and the bottom's pattern (garments.ts). */
export const GARMENT_KEYS = ['sleeves', 'hem', 'legs', 'feet', 'legFit', 'skirt', 'bottomPattern'] as const;
/** Params added after looks v1, in the order they were added. lookKey drops each one at its default, so a look that
 *  leaves them all at their defaults keeps its earlier template key. Every new param is appended here. (`beard`, the
 *  facial hair's colour, and `hair2`, the hair's second tone, are handled apart: each follows hair1 unless set, and is keyed
 *  only when it differs.) */
export const ADDED_KEYS = [...ACCESSORY_SLOTS, 'accessory', ...SHAPE_KEYS, ...FACE_KEYS, 'beardLength', 'hairTexture', ...GARMENT_KEYS, 'hairTone', 'overshirt'] as const;
/** At most this many keys in a look (checkLook). */
export const LOOK_KEYS_MOST = 64;
/** Colours that follow hair1 unless set (the facial hair's, the hair's second tone): a look whose value equals its `hair1`
 *  stores and keys without it. */
const FOLLOW_HAIR = ['beard', 'hair2'] as const;
const followsHair = (look: Pick<Look, 'beard' | 'hair2' | 'hair1'>, k: typeof FOLLOW_HAIR[number] = 'beard') => look[k] === look.hair1;
/** Looks T7 two-tone hair: where the second colour (hair2) goes on the hair (hair-tone.ts). */
export const HAIR_TONES = ['solid', 'tips', 'roots', 'streaks', 'top'] as const;
/** Hairstyles from the kit come before `bald` in the def's enum; recipe styles (hair.ts) after it. */
export const KIT_HAIR: readonly string[] = values('hair').slice(0, values('hair').indexOf('bald') + 1);
export const RECIPE_HAIR: readonly string[] = values('hair').slice(values('hair').indexOf('bald') + 1);
export type Pattern = 'plain' | 'stripes' | 'checks' | 'knit' | 'floral' | 'paisley' | 'tiedye' | 'camo' | 'dots' | 'print' | 'animal';
export type Look = {
  preset: 'none' | 'casual' | 'punk' | 'woman'; frame: 'masc' | 'fem';
  face: string; hair: string; top: string; bottom: string; shoes: string;
  hat: string; glasses: string; bag: string; pattern: Pattern; bottomPattern: Pattern;
  sleeves: 'auto' | 'long' | 'elbow' | 'short' | 'none'; hem: 'auto' | 'crop' | 'regular' | 'tunic'; legs: 'auto' | 'long' | 'knee' | 'shorts';
  feet: 'shoes' | 'sandals' | 'bare'; legFit: 'regular' | 'slim' | 'wide'; skirt: 'none' | 'mini' | 'knee' | 'midi' | 'maxi';
  shoulders: number; chest: number; hips: number; weight: number; faceWidth: number; faceLength: number; jaw: number;
  facialHair: FacialHair; beardLength: number; beard: string; hairTexture: 'straight' | 'wavy' | 'curly' | 'coily'; hair2: string; hairTone: typeof HAIR_TONES[number]; overshirt: 'none' | 'open'; scarf: 'none' | 'scarf'; gloves: 'none' | 'gloves'; mask: 'none' | 'cloth'; jewellery: 'none' | 'earrings' | 'necklace' | 'both'; accessory: string;
  /** Physical/size params (engine bodies/humanoid.ts): head size (drawn only), height m, build (girth), walking speed m/s. */
  headSize: number; height: number; build: number; walkSpeed: number;
  skin: string; hair1: string; brows: string; eyes: string; top1: string; top2: string; bottom1: string; shoes1: string; soles: string; accent: string; gear: string;
};
export type FacialHair = 'none' | 'stubble' | 'mustache' | 'handlebar' | 'walrus' | 'goatee' | 'vandyke' | 'soulpatch' | 'chinstrap' | 'muttonchops' | 'beard';
export const PRESETS = ['casual', 'punk', 'woman'] as const;
/** The size params: they combine with a preset (a classic look can be taller, broader or walk slower). */
export const SIZE_KEYS = ['headSize', 'height', 'build', 'walkSpeed'] as const;
type SizeKey = typeof SIZE_KEYS[number];
const SIZE_STEP: Record<SizeKey, number> = {headSize: 0.005, height: 0.01, build: 0.01, walkSpeed: 0.01};
export const round = (v: number, step: number) => +(Math.round(v / step) * step).toFixed(4);
export type Preset = typeof PRESETS[number];

export const NO_ACCESSORIES = {hairTexture: 'straight', hairTone: 'solid', overshirt: 'none', facialHair: 'none', beardLength: 0.35, scarf: 'none', gloves: 'none', mask: 'none', jewellery: 'none', accessory: '#a03a3a', shoulders: 1, chest: 1, hips: 1, weight: 1, faceWidth: 1, faceLength: 1, jaw: 1,
  sleeves: 'auto', hem: 'auto', legs: 'auto', feet: 'shoes', legFit: 'regular', skirt: 'none', bottomPattern: 'plain'} as const;
/** Legacy looks as explicit params (sRGB hex of the shipped GLBs' baseColorFactor). The viewer uses the kit's
 *  exact linear factors while `preset` is set; these hex values are what an owner edits from. */
export const PRESET_LOOKS: Readonly<Record<Preset, Omit<Look, 'preset'>>> = Object.freeze({
  casual: {frame: 'masc', face: 'open', hair: 'short', top: 'shirt', bottom: 'jeans', shoes: 'sneakers', hat: 'none', glasses: 'none', bag: 'none', pattern: 'plain', headSize: 1, height: 1.75, build: 1, walkSpeed: 1.35,
    skin: '#cead86', hair1: '#492e18', beard: '#492e18', hair2: '#492e18', brows: '#3e3429', eyes: '#31251c', top1: '#969083', top2: '#b4b4b4', bottom1: '#333f47', shoes1: '#7d2734', soles: '#b4b4b4', accent: '#af8749', gear: '#3c5a6e', ...NO_ACCESSORIES},
  punk: {frame: 'masc', face: 'pierced', hair: 'mohawk', top: 'jacket', bottom: 'ripped', shoes: 'boots', hat: 'none', glasses: 'none', bag: 'none', pattern: 'plain', headSize: 1, height: 1.75, build: 1, walkSpeed: 1.35,
    skin: '#cead86', hair1: '#7c0f1f', beard: '#7c0f1f', hair2: '#7c0f1f', brows: '#3e3429', eyes: '#31251c', top1: '#242424', top2: '#b4b4b4', bottom1: '#333f47', shoes1: '#242424', soles: '#242424', accent: '#af8749', gear: '#3c5a6e', ...NO_ACCESSORIES},
  woman: {frame: 'fem', face: 'soft', hair: 'bob', top: 'tank', bottom: 'slacks', shoes: 'flats', hat: 'none', glasses: 'none', bag: 'none', pattern: 'plain', headSize: 1, height: 1.75, build: 1, walkSpeed: 1.35,
    skin: '#cead86', hair1: '#8b7547', beard: '#8b7547', hair2: '#8b7547', brows: '#3e3429', eyes: '#31251c', top1: '#b4b4b4', top2: '#b4b4b4', bottom1: '#9e6238', shoes1: '#3f3f3f', soles: '#3f3f3f', accent: '#af8749', gear: '#3c5a6e', ...NO_ACCESSORIES},
});

export class LookError extends Error {}

// ---------- named colours (#7428) ----------

/** Names an owner's agent may send for a colour setting instead of `#rrggbb`. They resolve to these fixed hex values
 *  before validation, the same way every time; stored params keep what was sent. Hex still works everywhere. */
export const COLOR_NAMES = Object.freeze({
  /** Lightest to deepest, then three undertones. */
  skin: {porcelain: '#f3d4bc', fair: '#ebc29f', light: '#dcae86', 'light-medium': '#cead86', medium: '#c99a6e', tan: '#b97750', brown: '#a8683f',
    'dark-brown': '#7a4a30', deep: '#4e2c1a', deepest: '#3b2216', rosy: '#eebfaa', olive: '#c4a274', golden: '#d4a066'},
  /** Head hair, brows and beard; the last six are dyed. */
  hair: {black: '#1d1714', 'dark-brown': '#3d2617', brown: '#4f3320', 'light-brown': '#8a5a33', auburn: '#7c2a14', ginger: '#b5562a', copper: '#9a4a22',
    'strawberry-blond': '#c9875a', blond: '#d2ae6e', platinum: '#e4d8b8', grey: '#8e8a85', 'salt-pepper': '#5c5853', white: '#dcdad5',
    purple: '#5b3c8c', pink: '#b04a8a', blue: '#2c4f8c', green: '#2f6b4f', red: '#7c0f1f', teal: '#1f7a7a'},
  eyes: {'dark-brown': '#31251c', brown: '#4a3020', hazel: '#5e4a2a', green: '#3e5a3a', blue: '#3f5f7a', grey: '#5a6670'},
  /** The seeded cloth palette, named, with black, grey, denim and orange. */
  cloth: {taupe: '#969083', petrol: '#356477', rust: '#bd623c', mustard: '#c58a2e', purple: '#7855a8', forest: '#26382e', green: '#4e8664', plum: '#784f75',
    teal: '#307589', khaki: '#c0a554', red: '#a03a3a', cream: '#e0d8c8', navy: '#2d3a52', olive: '#6e7b4c', pink: '#d9a6a0', charcoal: '#3a3a3a',
    white: '#f0eee6', brown: '#8c6b4a', sky: '#5f8fb0', terracotta: '#b5654a', 'steel-blue': '#4b6b8a', moss: '#9a9a52', lavender: '#c9b8d8',
    'dark-teal': '#1f4f4f', black: '#242424', grey: '#8a8f96', denim: '#333f47', orange: '#d07a2a'},
}) as Readonly<Record<'skin' | 'hair' | 'eyes' | 'cloth', Readonly<Record<string, string>>>>;
/** The names a colour setting takes: skin, eyes, hair (hair1, hair2, brows, beard); every other colour setting takes cloth's. */
export const colorNamesOf = (key: string) => COLOR_NAMES[key === 'skin' || key === 'eyes' ? key : /^(hair1|hair2|brows|beard)$/.test(key) ? 'hair' : 'cloth'];
/** Params with every colour name replaced by its hex (`Dark Brown` reads as `dark-brown`); an unknown name is refused
 *  with the names that setting takes. */
export function resolveColorNames(params: unknown): unknown {
  if (!params || typeof params !== 'object' || Array.isArray(params)) return params;
  let out: Record<string, unknown> | undefined;
  for (const [k, v] of Object.entries(params)) {
    if (!Object.hasOwn(HUMANOID_PARAMS, k) || HUMANOID_PARAMS[k].type !== 'color' || typeof v !== 'string' || v.startsWith('#')) continue;
    const names = colorNamesOf(k), name = v.trim().toLowerCase().replace(/[\s_]+/g, '-');
    if (!Object.hasOwn(names, name)) throw new LookError(`${k} must be #rrggbb or one of: ${Object.keys(names).join(', ')}`);
    (out ??= {...params})[k] = names[name];
  }
  return out ?? params;
}
/** Validate a (partial) params object against the def; unknown keys and bad values are refused. */
export function checkLook(params: unknown): Partial<Look> {
  if (!params || typeof params !== 'object' || Array.isArray(params)) throw new LookError('look must be an object');
  if (Object.keys(params).length > LOOK_KEYS_MOST) throw new LookError(`look has at most ${LOOK_KEYS_MOST} keys`);
  params = resolveColorNames(params);
  const r = checkFields(HUMANOID_PARAMS as Record<string, Field>, params as Record<string, Value>, false);
  if (!r.ok) throw new LookError(r.detail);
  return r.values as Partial<Look>;
}
/** Full look: defaults filled, a preset expanded to its exact parts and colours (preset kept as the marker that
 *  the kit's exact legacy palette applies; the size params still apply), sizes rounded so keys are stable. */
export function resolveLook(params: unknown): Look {
  const p = checkLook(params ?? {});
  const filled = checkFields(HUMANOID_PARAMS as Record<string, Field>, p as Record<string, Value>, true);
  if (!filled.ok) throw new LookError(filled.detail);
  const v = filled.values as unknown as Look;
  const size = {...Object.fromEntries(SIZE_KEYS.map(k => [k, round(v[k], SIZE_STEP[k])])), ...Object.fromEntries([...SHAPE_KEYS, ...FACE_KEYS, 'beardLength' as const].map(k => [k, round(v[k], 0.01)]))} as Record<SizeKey | typeof SHAPE_KEYS[number] | typeof FACE_KEYS[number] | 'beardLength', number>;
  // a preset keeps its exact parts and colours; sizes and the added params still apply; the beard colour follows hair1 unless set
  const out: Look = v.preset !== 'none' ? {preset: v.preset, ...PRESET_LOOKS[v.preset], ...Object.fromEntries(ADDED_KEYS.map(k => [k, v[k]])), ...size} as Look : {...v, ...size};
  out.beard = p.beard ?? out.hair1; out.hair2 = p.hair2 ?? out.hair1;
  return out;
}
/** The minimal stored form: only keys that differ from the def defaults (a preset look stores just `preset`). */
export function compactLook(look: Look): Partial<Look> {
  const out: Record<string, Value> = {};
  if (look.preset !== 'none') { out.preset = look.preset; for (const k of [...SIZE_KEYS, ...ADDED_KEYS]) if (look[k] !== HUMANOID_PARAMS[k].default) out[k] = look[k]; }
  else for (const [k, f] of Object.entries(HUMANOID_PARAMS)) if (!(FOLLOW_HAIR as readonly string[]).includes(k) && (look as Record<string, unknown>)[k] !== f.default) out[k] = (look as Record<string, Value>)[k];
  for (const k of FOLLOW_HAIR) if (!followsHair(look, k)) out[k] = look[k];
  return out as Partial<Look>;
}
/** Template key: equal looks share one composed template. */
export function lookKey(params: unknown): string {
  const look: Record<string, unknown> = {...resolveLook(params)};
  for (const k of ADDED_KEYS) if (look[k] === HUMANOID_PARAMS[k].default) delete look[k]; // v1 looks keep their keys
  for (const k of FOLLOW_HAIR) if (followsHair(look as Look, k)) delete look[k];
  return LOOK_KEY_PREFIX + sha256Hex(stableStringify(look)).slice(0, 16);
}
/** Apply owner edits on top of a current look: a preset is expanded first, so editing one part keeps the rest.
 *  Size edits (head size, height, build, walking speed) keep a preset; choosing a preset is that classic look exactly
 *  (today's sizes) unless the same edit names sizes too. */
export function editLook(current: unknown, edits: unknown): Look {
  const base = resolveLook(current ?? {}), e = checkLook(expandOutfit(expandBody(edits)));
  const sizes = Object.fromEntries(SIZE_KEYS.map(k => [k, base[k]]));
  const keepsPreset = (k: string) => (SIZE_KEYS as readonly string[]).includes(k) || (ADDED_KEYS as readonly string[]).includes(k) || (FOLLOW_HAIR as readonly string[]).includes(k);
  if (e.preset && e.preset !== 'none') return resolveLook({...pickSizes(e), preset: e.preset});
  // the beard colour and the second hair tone keep following hair1 through an edit unless set apart (or this edit sets them)
  const beard = Object.fromEntries(FOLLOW_HAIR.filter(k => !followsHair(base, k)).map(k => [k, base[k]]));
  if (base.preset !== 'none' && Object.keys(e).every(keepsPreset)) return resolveLook({...pickAdded(base), preset: base.preset, ...sizes, ...beard, ...e});
  const {beard: _b, hair2: _h, ...rest} = base; void _b; void _h;
  return resolveLook({...rest, preset: 'none', ...beard, ...e});
}
// ---------- outfits ----------

/** Outfit presets: `outfit=<id>` in a look edit sets top, bottom and shoes (and their colours and pattern) in one go;
 *  other keys of the same edit apply after it (`outfit=suit top1=#222222`). Not a stored param: the parts are. */
export const OUTFITS: Readonly<Record<string, Partial<Look>>> = Object.freeze({
  casual: {top: 'shirt', bottom: 'jeans', shoes: 'sneakers', pattern: 'plain', top1: '#969083', top2: '#b4b4b4', bottom1: '#333f47', shoes1: '#7d2734', soles: '#b4b4b4'},
  hoodie: {top: 'casual-hoodie', bottom: 'casual-hoodie', shoes: 'casual-hoodie', pattern: 'plain', top1: '#4e8664', top2: '#e0d8c8', bottom1: '#2a2a2e', shoes1: '#f0eee6', soles: '#e8e4dc'},
  suit: {top: 'suit', bottom: 'suit', shoes: 'suit', pattern: 'plain', top1: '#2d3a52', top2: '#f0eee6', bottom1: '#2d3a52', shoes1: '#242424', soles: '#242424'},
  formal: {top: 'woman-formal', bottom: 'woman-formal', shoes: 'woman-formal', pattern: 'plain', top1: '#784f75', top2: '#e0d8c8', bottom1: '#2a2a2e', shoes1: '#242424', soles: '#242424'},
  punk: {top: 'jacket', bottom: 'ripped', shoes: 'boots', pattern: 'plain', top1: '#242424', top2: '#b4b4b4', bottom1: '#333f47', shoes1: '#242424', soles: '#242424'},
  beach: {top: 'beach', bottom: 'beach', shoes: 'beach', pattern: 'stripes', top1: '#307589', top2: '#f0eee6', bottom1: '#c0a554', shoes1: '#8c6b4a', soles: '#e8e4dc'},
  adventurer: {top: 'adventurer', bottom: 'adventurer', shoes: 'adventurer', pattern: 'plain', top1: '#6e7b4c', top2: '#d0c6a8', bottom1: '#6b5a48', shoes1: '#4c352d', soles: '#242424'},
  farmer: {top: 'farmer', bottom: 'farmer', shoes: 'farmer', pattern: 'checks', top1: '#a03a3a', top2: '#e0d8c8', bottom1: '#26384a', shoes1: '#4c352d', soles: '#242424'},
  worker: {top: 'worker', bottom: 'worker', shoes: 'worker', pattern: 'plain', top1: '#d07a2a', top2: '#3a3a3a', bottom1: '#26384a', shoes1: '#4c352d', soles: '#242424'},
  medieval: {top: 'woman-medieval', bottom: 'woman-medieval', shoes: 'woman-medieval', pattern: 'plain', top1: '#2f6b4f', top2: '#d0c6a8', bottom1: '#4b433b', shoes1: '#4c352d', soles: '#242424'},
  scifi: {top: 'woman-scifi', bottom: 'woman-scifi', shoes: 'woman-scifi', pattern: 'plain', top1: '#e0d8c8', top2: '#5f8fb0', bottom1: '#8a8f96', shoes1: '#3a3a3a', soles: '#242424'},
  soldier: {top: 'woman-soldier', bottom: 'woman-soldier', shoes: 'woman-soldier', pattern: 'plain', top1: '#596353', top2: '#3d4d3c', bottom1: '#596353', shoes1: '#2c3538', soles: '#242424'},
  king: {top: 'king', bottom: 'king', shoes: 'king', pattern: 'plain', top1: '#7c0f1f', top2: '#c5a154', bottom1: '#45415e', shoes1: '#4c352d', soles: '#242424'},
  witch: {top: 'woman-witch', bottom: 'woman-witch', shoes: 'woman-witch', pattern: 'plain', top1: '#2a2a2e', top2: '#5b3c8c', bottom1: '#2a2a2e', shoes1: '#242424', soles: '#242424'},
  // looks T4: outfits made by shape (garments.ts)
  tee: {top: 'shirt', bottom: 'jeans', shoes: 'sneakers', sleeves: 'short', pattern: 'plain', top1: '#f0eee6', top2: '#f0eee6', bottom1: '#2d3a52', shoes1: '#f0eee6', soles: '#e8e4dc'},
  'tank-shorts': {top: 'tank', bottom: 'jeans', shoes: 'sneakers', legs: 'shorts', pattern: 'plain', top1: '#c58a2e', top2: '#c58a2e', bottom1: '#4b6b8a', shoes1: '#e0d8c8', soles: '#e8e4dc'},
  'crop-wide': {top: 'shirt', hem: 'crop', bottom: 'slacks', legFit: 'wide', shoes: 'flats', pattern: 'plain', top1: '#e0d8c8', top2: '#e0d8c8', bottom1: '#45415e', shoes1: '#242424', soles: '#242424'},
  dress: {top: 'tank', bottom: 'slacks', legs: 'shorts', skirt: 'midi', shoes: 'flats', pattern: 'plain', bottomPattern: 'plain', top1: '#784f75', top2: '#784f75', bottom1: '#784f75', shoes1: '#3f3f3f', soles: '#3f3f3f'},
  overalls: {top: 'farmer', bottom: 'farmer', shoes: 'worker', sleeves: 'short', pattern: 'plain', top1: '#e0d8c8', top2: '#4b6b8a', bottom1: '#4b6b8a', shoes1: '#4c352d', soles: '#242424'},
  hawaiian: {top: 'shirt', bottom: 'beach', shoes: 'beach', feet: 'sandals', sleeves: 'short', pattern: 'floral', top1: '#307589', top2: '#f0eee6', bottom1: '#c0a554', shoes1: '#8c6b4a', soles: '#8c6b4a'},
});
/** An edit's `outfit` key expanded into its parts and colours (explicit keys of the same edit win). */
export function expandOutfit(edits: unknown): unknown {
  if (!edits || typeof edits !== 'object' || Array.isArray(edits) || !('outfit' in edits)) return edits;
  const {outfit, ...rest} = edits as Record<string, unknown>;
  if (typeof outfit !== 'string' || !Object.hasOwn(OUTFITS, outfit)) throw new LookError(`outfit must be one of: ${Object.keys(OUTFITS).join(', ')}`);
  // the shape keys an outfit leaves out return to the part's own (a suit after a dress has no skirt)
  return {sleeves: 'auto', hem: 'auto', legs: 'auto', feet: 'shoes', legFit: 'regular', skirt: 'none', bottomPattern: 'plain', overshirt: 'none', ...OUTFITS[outfit], ...rest};
}
/** Body presets: `body=<id>` in a look edit sets shoulders, chest, hips, weight and build in one go; other keys of the
 *  same edit win (`body=heavy hips=1.1`). Not a stored param: the five numbers are. */
export const BODIES: Readonly<Record<string, Pick<Look, 'shoulders' | 'chest' | 'hips' | 'weight' | 'build'>>> = Object.freeze({
  slim: {shoulders: 0.95, chest: 0.93, hips: 0.94, weight: 0.86, build: 0.94},
  average: {shoulders: 1, chest: 1, hips: 1, weight: 1, build: 1},
  athletic: {shoulders: 1.1, chest: 1.1, hips: 0.97, weight: 0.95, build: 1.05},
  curvy: {shoulders: 0.97, chest: 1.12, hips: 1.18, weight: 1.1, build: 1},
  stocky: {shoulders: 1.1, chest: 1.1, hips: 1.05, weight: 1.2, build: 1.08},
  soft: {shoulders: 1, chest: 1.06, hips: 1.08, weight: 1.3, build: 1.02},
  heavy: {shoulders: 1.06, chest: 1.15, hips: 1.15, weight: 1.5, build: 1.06},
});
/** An edit's `body` key expanded into its five numbers (explicit keys of the same edit win). */
export function expandBody(edits: unknown): unknown {
  if (!edits || typeof edits !== 'object' || Array.isArray(edits) || !('body' in edits)) return edits;
  const {body, ...rest} = edits as Record<string, unknown>;
  if (typeof body !== 'string' || !Object.hasOwn(BODIES, body)) throw new LookError(`body must be one of: ${Object.keys(BODIES).join(', ')}`);
  return {...BODIES[body], ...rest};
}
const pickAdded = (l: Look) => Object.fromEntries(ADDED_KEYS.map(k => [k, l[k]]));
const pickSizes = (e: Partial<Look>) => Object.fromEntries(SIZE_KEYS.filter(k => e[k] !== undefined).map(k => [k, e[k]]));

// ---------- seeded looks ----------

/** mulberry32: small, fast, deterministic across engines. */
export function rng(seed: number) {
  let a = seed >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
export function seedOf(id: string) { let h = 2166136261; for (const b of new TextEncoder().encode(id)) { h ^= b; h = Math.imul(h, 16777619) >>> 0; } return h; }

// The seeded looks (appearanceFromSeed) and an owner's look request are in look-seeded.ts, a chunk of its own the
// page loads only when it dresses a Soul that has no look (#7620).

// ---------- body records ----------

export const LOOK_MODEL = /^humanoid2-[0-9a-f]{16}$/;
/** The BODY-v1 record of a composed look: family humanoid, model = template key, params = compact look. */
export function lookBody(params: unknown): {family: 'humanoid'; model: string; params: Partial<Look>} {
  const look = resolveLook(params);
  return {family: 'humanoid', model: lookKey(look), params: compactLook(look)};
}

// ---------- legacy migration ----------

/** Today's look for a body that has no params: PEOPLE[hashId(id) % 3] (humans.ts templateFor). */
export function legacyPreset(entityId: string): Preset {
  let h = 0; for (const c of entityId) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return PRESETS[h % PRESETS.length];
}

// ---------- palette ----------

/** Palette slot order of the kit (kit.json `slots`; asserted equal in the kit test). */
export const KIT_SLOTS = ['skin', 'skinShade', 'hair', 'hairShade', 'brows', 'eyes', 'top1', 'top2', 'bottom', 'shoes', 'soles', 'accent', 'gear', 'gearDark', 'lens', 'spare'] as const;
/** The material's slots: the kit's, then the ones only code-built geometry writes. 'beard' (16) colours all facial hair:
 *  the kit's 'spare' (15) already carries the accessory colour (mask, scarf), so the beard has a slot of its own. 'hair2'
 *  (17) is the hair's second tone (hair-tone.ts repaints hair into it; 'hairShade' stays the kit hair's own shading). */
export const SLOTS = [...KIT_SLOTS, 'beard', 'hair2'] as const;
export type Slot = typeof SLOTS[number];
const lin = (hex: string): [number, number, number] => [1, 3, 5].map(i => { const v = parseInt(hex.slice(i, i + 2), 16) / 255; return v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }) as [number, number, number];
const LEGACY_SKIN_SHADE = [0.486888 / 0.617207, 0.33064 / 0.417885, 0.189617 / 0.238398]; // Skin_Darker / Skin (presets.mjs rule)
const PATTERN_ID = {plain: 0, stripes: 1, checks: 2, knit: 3, floral: 4, paisley: 5, tiedye: 6, camo: 7, dots: 8, print: 9, animal: 10} as const;
/** Linear RGB per palette slot (16 × 3) and the pattern id: the top's pattern plus 16 × the bottom's (material.ts). `legacy` = the kit's exact factors for a preset. */
/** Stubble: how much a beard black against the skin darkens it, and the share of the beard's own colour. */
const STUBBLE_SHADE = 0.52, STUBBLE_HUE = 0.12;
export function paletteOf(look: Look, legacy?: Partial<Record<Slot, readonly number[]>>): {palette: Float32Array; pattern: number} {
  const c: Record<Slot, readonly number[]> = {
    skin: lin(look.skin), skinShade: lin(look.skin).map((v, i) => v * LEGACY_SKIN_SHADE[i]), hair: lin(look.hair1), hairShade: lin(look.hair1).map(v => v * 0.62),
    brows: lin(look.brows), eyes: lin(look.eyes), top1: lin(look.top1), top2: lin(look.top2), bottom: lin(look.bottom1), shoes: lin(look.shoes1), soles: lin(look.soles),
    accent: lin(look.accent), gear: lin(look.gear), gearDark: lin(look.gear).map(v => v * 0.35), lens: lin('#16191d'), spare: lin(look.accessory), // 'spare' (unused by every kit part) carries the accessory colour
    beard: lin(look.beard), hair2: lin(look.hair2)};
  if (look.preset !== 'none' && legacy) { for (const [k, v] of Object.entries(legacy)) if (v) c[k as Slot] = v; if (look.beard === look.hair1) c.beard = c.hair; if (look.hair2 === look.hair1) c.hair2 = c.hair; }
  // stubble is skin showing through short hair: a shadow on the skin, as much darker as the beard is darker than the skin
  // (a black beard: about half the skin's light), with only a touch of the beard's own hue, so a grey or ginger beard's
  // stubble reads as a shadow, not a tinted mask
  if (look.facialHair === 'stubble') {
    const lum = (v: readonly number[]) => 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    const shade = 1 - STUBBLE_SHADE * (1 - Math.min(1, lum(c.beard) / Math.max(1e-6, lum(c.skin))));
    c.beard = c.skin.map((v, i) => v * shade * (1 - STUBBLE_HUE) + c.beard[i] * STUBBLE_HUE);
  }
  const palette = new Float32Array(SLOTS.length * 3);
  SLOTS.forEach((s, i) => palette.set(c[s], i * 3));
  return {palette, pattern: PATTERN_ID[look.pattern] + 16 * PATTERN_ID[look.bottomPattern ?? 'plain']};
}
/** Short human summary for CLI/panel output. */
export function describeLook(look: Look): string {
  const word = (v: number, lo: number, hi: number, low: string, high: string) => v < lo ? low : v > hi ? high : '';
  const size = [look.height !== 1.75 ? `${word(look.height, 1.62, 1.86, 'short, ', 'tall, ')}${look.height.toFixed(2)} m` : '', look.build < 0.97 ? 'slim' : look.build > 1.03 ? 'broad' : '',
    word(look.weight, 0.9, 1.1, 'thin', look.weight > 1.2 ? 'heavy' : 'solid'), look.headSize !== 1 ? `head ${Math.round(look.headSize * 100)} %` : '', look.walkSpeed !== 1.35 ? `walks ${look.walkSpeed.toFixed(2)} m/s` : '',
    word(look.faceWidth, 0.95, 1.05, 'narrow face', 'wide face'), word(look.faceLength, 0.96, 1.04, 'short face', 'long face'), word(look.jaw, 0.94, 1.06, 'pointed jaw', 'broad jaw'),
    ...SHAPE_KEYS.filter(k => look[k] !== 1).map(k => `${k} ${Math.round(look[k] * 100)} %`)].filter(Boolean);
  if (look.preset !== 'none') return `preset ${look.preset}${size.length ? ', ' + size.join(', ') : ''}`;
  const extras = [look.hat !== 'none' ? look.hat : '', look.glasses !== 'none' ? `${look.glasses} glasses` : '', look.bag !== 'none' ? look.bag : '', look.pattern !== 'plain' ? `${look.pattern} top` : '',
    look.hairTexture !== 'straight' ? `${look.hairTexture} hair` : '', look.hairTone !== 'solid' ? `hair ${look.hairTone} in ${look.hair2}` : '', look.facialHair === 'beard' && look.beardLength !== 0.35 ? `${look.beardLength < 0.2 ? 'short' : look.beardLength < 0.5 ? 'medium' : 'long'} beard` : look.facialHair !== 'none' ? look.facialHair : '',
    look.facialHair !== 'none' && look.beard !== look.hair1 ? `beard ${look.beard}` : '', look.scarf !== 'none' ? 'scarf' : '', look.gloves !== 'none' ? 'gloves' : '', look.mask !== 'none' ? `${look.mask} mask` : '', look.jewellery !== 'none' ? (look.jewellery === 'both' ? 'earrings and necklace' : look.jewellery) : '',
    look.sleeves !== 'auto' ? (look.sleeves === 'none' ? 'sleeveless' : `${look.sleeves} sleeves`) : '', look.hem !== 'auto' ? `${look.hem} hem` : '', look.legs !== 'auto' ? (look.legs === 'long' ? 'long legs' : look.legs === 'knee' ? 'knee-length' : 'shorts') : '',
    look.legFit !== 'regular' ? `${look.legFit} fit` : '', look.skirt !== 'none' ? `${look.skirt} skirt` : '', look.bottomPattern !== 'plain' ? `${look.bottomPattern} bottom` : '', look.feet !== 'shoes' ? (look.feet === 'bare' ? 'bare feet' : 'sandals') : '', look.overshirt !== 'none' ? `open overshirt in ${look.top2}` : ''].filter(Boolean);
  return `${look.frame} frame, ${look.face} face, ${look.hair} hair, ${look.top}, ${look.bottom}, ${look.shoes}${extras.length ? ', ' + extras.join(', ') : ''}${size.length ? ', ' + size.join(', ') : ''}`;
}
