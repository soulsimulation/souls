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
const values = (k: string) => (HUMANOID_PARAMS[k] as EnumField).values;
/** Kit faces whose head part carries its own headgear (hat, crown, helmet, hood: kit landmark top above 1.84 m). They take
 *  no extra hat or glasses and hide hair as a hat does; seeded looks never pick them. */
export const HEADGEAR_FACES: ReadonlySet<string> = new Set(['farmer', 'king', 'spacesuit', 'swat', 'worker', 'woman-medieval', 'woman-witch', 'woman-worker']);
const CLASSIC = {face: ['open', 'pierced', 'soft'], hair: ['short', 'mohawk', 'bob', 'bald']};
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
const RECIPE_HAIR: readonly string[] = values('hair').slice(values('hair').indexOf('bald') + 1);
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
const round = (v: number, step: number) => +(Math.round(v / step) * step).toFixed(4);
export type Preset = typeof PRESETS[number];

const NO_ACCESSORIES = {hairTexture: 'straight', hairTone: 'solid', overshirt: 'none', facialHair: 'none', beardLength: 0.35, scarf: 'none', gloves: 'none', mask: 'none', jewellery: 'none', accessory: '#a03a3a', shoulders: 1, chest: 1, hips: 1, weight: 1, faceWidth: 1, faceLength: 1, jaw: 1,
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
const SKIN = ['#f3d4bc', '#ebc29f', '#dcae86', '#cead86', '#c99a6e', '#b97750', '#a8683f', '#8f5b3f', '#7a4a30', '#64391f', '#4e2c1a', '#3b2216'];
const HAIR = ['#1d1714', '#2b1d14', '#3d2617', '#4f3320', '#6b4428', '#8a5a33', '#a8743f', '#c49a5f', '#ddc28e', '#8e8a85', '#cfccc6', '#7c2a14'];
const DYED = ['#7c0f1f', '#2c4f8c', '#2f6b4f', '#b04a8a', '#5b3c8c', '#d07a2a'];
const EYES = ['#31251c', '#4a3020', '#5e4a2a', '#3e5a3a', '#3f5f7a', '#5a6670'];
const CLOTH = ['#969083', '#356477', '#bd623c', '#c58a2e', '#7855a8', '#26382e', '#4e8664', '#784f75', '#307589', '#c0a554', '#a03a3a', '#e0d8c8',
  '#2d3a52', '#6e7b4c', '#d9a6a0', '#3a3a3a', '#f0eee6', '#8c6b4a', '#5f8fb0', '#b5654a', '#4b6b8a', '#9a9a52', '#c9b8d8', '#1f4f4f'];
const BOTTOMS = ['#333f47', '#26384a', '#303b43', '#45415e', '#3d4d3c', '#4b433b', '#596353', '#9e6238', '#2a2a2e', '#6b5a48', '#8a8f96', '#1f2f45'];
const SHOES = ['#7d2734', '#242424', '#3f3f3f', '#4c352d', '#2c3538', '#e0d8c8', '#8c6b4a', '#2d3a52', '#a03a3a', '#f0eee6'];
const SOLES = ['#b4b4b4', '#e8e4dc', '#242424', '#6b5a48'];
const GEAR = ['#3c5a6e', '#7d5a3a', '#4e6b3c', '#a8743f', '#3a3a3a', '#8c3a3a', '#d0c6a8', '#2d3a52', '#c58a2e', '#5b3c8c'];
const ACCENT = ['#af8749', '#c5a154', '#adb7bc', '#2a2a2a', '#8c3a3a'];
/** Share of seeded looks with a recipe hairstyle (the rest take a kit hairstyle), and the weights per frame. */
const SEEDED_RECIPE_SHARE = 0.75;
export const SEEDED_RECIPE_HAIR: {masc: [string, number][]; fem: [string, number][]} = {
  masc: [['crop', 3], ['buzz', 2], ['receding', 2], ['textured-top', 2.5], ['slick-back', 1.2], ['curly-top', 1.5], ['halo', 0.6], ['afro', 0.8], ['cornrows', 0.5], ['shaved', 1.2], ['side-shave', 0.3],
    ['man-bun', 0.6], ['locs', 0.4], ['short-locs', 0.4], ['mullet', 0.4], ['shag', 0.3], ['mid-wavy', 0.3], ['curly-shoulder', 0.3], ['slick-pony', 0.2], ['top-knot', 0.2], ['long-straight', 0.15],
    ['spiky', 1], ['tousled', 1.8], ['quiff', 1], ['side-part', 1.2]],
  fem: [['pixie', 2], ['crop', 0.6], ['side-shave', 0.6], ['curly-top', 0.6], ['halo', 1.2], ['afro', 0.8], ['cornrows', 0.6], ['buzz', 0.25],
    ['long-straight', 1.6], ['long-wavy', 1.6], ['mid-wavy', 1.3], ['wavy-bob', 1], ['chin-bob', 1], ['curly-shoulder', 1], ['curtain', 0.9], ['ponytail-low', 0.9], ['very-long', 0.6],
    ['shag', 0.6], ['bob-bangs', 0.6], ['half-up', 0.6], ['messy-bun', 0.6], ['high-bun', 0.5], ['braid', 0.5], ['braids-two', 0.5], ['slick-pony', 0.3], ['locs', 0.5], ['short-locs', 0.3],
    ['two-buns', 0.2], ['man-bun', 0.15], ['top-knot', 0.15], ['mullet', 0.1], ['tousled', 0.4], ['spiky', 0.15], ['quiff', 0.15], ['side-part', 0.2]],
};
/** Styles an older look's hair thins to (masc), and the styles whose look depends on a tight curl. */
const THINNING = ['receding', 'shaved', 'buzz', 'crop', 'side-part', 'slick-back'] as const;
const CURLED = new Set(['afro', 'halo', 'curly-top', 'curly-shoulder', 'cornrows', 'locs', 'short-locs']);
/** Seeded clothes: everyday kit parts mostly, work and costume parts now and then (every value is still drawn). */
const EVERYDAY_TOP = [['shirt', 6], ['tank', 3], ['jacket', 2.5], ['casual-hoodie', 3], ['suit', 1.2], ['beach', 1.5], ['woman-formal', 1.2], ['woman-suit', 1], ['woman-punk', 1], ['adventurer', 0.6], ['woman-adventurer', 0.6], ['worker', 0.4], ['woman-worker', 0.4], ['farmer', 0.4]] as const;
const EVERYDAY_BOTTOM = [['jeans', 6], ['slacks', 3.5], ['ripped', 1.5], ['beach', 1.5], ['casual-hoodie', 1.5], ['suit', 1.2], ['woman-formal', 1], ['woman-suit', 1], ['woman-punk', 0.8], ['adventurer', 0.6], ['woman-adventurer', 0.6], ['worker', 0.4], ['woman-worker', 0.4], ['farmer', 0.4]] as const;
const EVERYDAY_SHOES = [['sneakers', 6], ['boots', 3], ['flats', 2.5], ['casual-hoodie', 1.5], ['suit', 1.2], ['beach', 1], ['woman-formal', 1], ['woman-suit', 0.8], ['woman-punk', 0.8], ['adventurer', 0.8], ['woman-adventurer', 0.6], ['worker', 0.5], ['woman-worker', 0.4], ['farmer', 0.4]] as const;
const COSTUME = 0.04;
const pickW = <T,>(r: () => number, items: readonly (readonly [T, number])[]) => { let x = r() * items.reduce((a, [, w]) => a + w, 0); for (const [v, w] of items) { if ((x -= w) < 0) return v; } return items[items.length - 1][0]; };
const pick = <T,>(r: () => number, items: readonly T[]) => items[Math.floor(r() * items.length) % items.length];
const GREYS = ['#8e8a85', '#b5b0a8', '#cfccc6', '#6f6a64', '#5c5853', '#dcdad5'];
const lighten = (hex: string, k: number) => '#' + [1, 3, 5].map(i => Math.min(255, Math.round(parseInt(hex.slice(i, i + 2), 16) * k + 18)).toString(16).padStart(2, '0')).join('');
const darken = (hex: string, k: number) => '#' + [1, 3, 5].map(i => Math.round(parseInt(hex.slice(i, i + 2), 16) * k).toString(16).padStart(2, '0')).join('');
/** A complete, varied, plausible look from a seed (births and `body look --random`). Owner choices override;
 *  the stored params are the truth, never the seed. One pass over the whole range: body (height 1.50–2.00 m by frame,
 *  weight 0.8–1.6 with the girths following it), face shape, an age that greys and thins hair, hair style, curl and
 *  tone, facial hair, everyday garments cut and layered by shape, patterns, and props. */
export function appearanceFromSeed(seed: number): Look {
  // seeds are mixed first (murmur3's finaliser): neighbouring seeds' first draws are otherwise correlated in mulberry32
  let h = seed >>> 0; h ^= h >>> 16; h = Math.imul(h, 0x85ebca6b); h ^= h >>> 13; h = Math.imul(h, 0xc2b2ae35); h ^= h >>> 16;
  const r = rng(h);
  const n = () => Math.sqrt(-2 * Math.log(1 - r())) * Math.cos(2 * Math.PI * r());
  const clamp = (k: string, v: number) => { const f = HUMANOID_PARAMS[k] as {min: number; max: number}; return Math.min(f.max, Math.max(f.min, v)); };
  const num = (k: string, v: number, step = 0.01) => round(clamp(k, v), step);
  const frame = r() < 0.5 ? 'masc' : 'fem', masc = frame === 'masc', fem = !masc;
  // body: heights by frame; weight mostly 0.88–1.15, a quarter fuller (to 1.6), a few slight; girths follow weight
  const height = num('height', masc ? 1.77 + 0.075 * n() : 1.65 + 0.07 * n());
  const fuller = r(), weight = num('weight', fuller < 0.25 ? 1.22 + 0.14 * Math.abs(n()) : fuller < 0.3 ? 0.86 + 0.03 * n() : 1.01 + 0.06 * n()), heavy = Math.max(0, weight - 1);
  const shoulders = num('shoulders', (masc ? 1.04 : 0.96) + 0.035 * n() + 0.08 * heavy);
  const chest = num('chest', (masc ? 1.02 : 1.03) + 0.035 * n() + 0.3 * heavy), hips = num('hips', (masc ? 0.98 : 1.06) + 0.035 * n() + 0.3 * heavy);
  const faceWidth = num('faceWidth', 1 + 0.03 * n() + 0.1 * heavy), faceLength = num('faceLength', 1 + 0.03 * n()), jaw = num('jaw', (masc ? 1.03 : 0.96) + 0.04 * n());
  const build = num('build', 0.97 + r() * 0.06), headSize = round(0.98 + r() * 0.04, 0.005);
  // skin and an age: about one look in five is older (grey hair, thinning on masc, more glasses)
  const skinAt = Math.floor(r() * SKIN.length) % SKIN.length, skin = SKIN[skinAt], deep = skinAt >= 7, older = r() < 0.2;
  const natural = deep && r() < 0.85 ? HAIR.slice(0, 4) : HAIR.filter(h => !GREYS.includes(h));
  const hair1 = older && r() < 0.75 ? pick(r, GREYS) : r() < 0.1 ? pick(r, DYED) : pick(r, natural);
  // hair: mostly recipe styles (with curl), the rest the kit's for the frame
  const kitFem = KIT_HAIR.filter(v => v.startsWith('woman-') && !HEADGEAR_FACES.has(v)), kitMasc = KIT_HAIR.filter(v => !v.startsWith('woman-') && !CLASSIC.hair.includes(v) && v !== 'bald' && !HEADGEAR_FACES.has(v));
  const kitHair = pickW(r, fem ? [['bob', 4], ['short', 1.5], ['mohawk', 0.7], ['bald', 0.4], ...kitFem.map(v => [v, 0.8] as const)] : [['short', 4], ['bob', 0.8], ['mohawk', 1.2], ['bald', 1.2], ...kitMasc.map(v => [v, 0.8] as const)]);
  const recipe = r() < SEEDED_RECIPE_SHARE, thinning = masc && older && r() < 0.6;
  const style = thinning ? pick(r, THINNING) : pickW(r, (fem ? SEEDED_RECIPE_HAIR.fem : SEEDED_RECIPE_HAIR.masc).filter(([v]) => RECIPE_HAIR.includes(v)));
  const hair = recipe || thinning ? style : kitHair;
  const curl = pickW(r, deep ? [['straight', 25], ['wavy', 15], ['curly', 25], ['coily', 35]] as const : [['straight', 58], ['wavy', 24], ['curly', 12], ['coily', 6]] as const);
  const hairTexture = !RECIPE_HAIR.includes(hair) ? 'straight' : CURLED.has(hair) && curl === 'straight' ? 'curly' : curl;
  const toned = !older && r() < 0.12, hairTone = toned ? pick(r, ['tips', 'roots', 'streaks', 'top'] as const) : 'solid';
  const hair2 = toned ? (r() < 0.5 ? lighten(hair1, 1.4) : pick(r, DYED)) : hair1;
  const face = pickW(r, fem ? [['soft', 3], ['open', 0.6], ...values('face').filter(v => v.startsWith('woman-') && !HEADGEAR_FACES.has(v)).map(v => [v, 0.8] as const)]
    : [['open', 3], ['pierced', 1.2], ...values('face').filter(v => !v.startsWith('woman-') && !CLASSIC.face.includes(v) && !HEADGEAR_FACES.has(v)).map(v => [v, 0.8] as const)]);
  // facial hair (masc): about 45 % bare, 20 % stubble, 25 % beards of varied length, 10 % the other styles; its colour is
  // apart from the hair 15 % of the time (greyer or lighter), on older looks grey half the time
  const facialHair = masc ? pickW(r, [['none', 45], ['stubble', 20], ['beard', 25], ['mustache', 1.5], ['handlebar', 1], ['walrus', 1], ['goatee', 1.5], ['vandyke', 1.5], ['soulpatch', 1], ['chinstrap', 1.2], ['muttonchops', 1.3]] as const) : 'none';
  const beardLength = facialHair === 'beard' ? round(r() ** 1.5, 0.05) : 0.35, apart = facialHair !== 'none' && r() < (older ? 0.5 : 0.15);
  const beard = apart ? (r() < 0.6 ? pick(r, GREYS) : lighten(hair1, 1.35)) : hair1;
  // clothes: everyday parts, a few costume parts, colours from the cloth palette
  const costume = (k: 'top' | 'bottom' | 'shoes', pool: readonly (readonly [string, number])[]) => r() < COSTUME ? pick(r, values(k).filter(v => !pool.some(([p]) => p === v))) : pickW(r, pool);
  const top = costume('top', EVERYDAY_TOP), bottom = costume('bottom', EVERYDAY_BOTTOM), shoes = costume('shoes', EVERYDAY_SHOES);
  const top1 = pick(r, CLOTH); let top2 = pick(r, CLOTH); if (top2 === top1) top2 = CLOTH[(CLOTH.indexOf(top1) + 7) % CLOTH.length];
  const pattern = pickW(r, [['plain', 48], ['stripes', 10], ['checks', 8], ['knit', 5], ['floral', 5], ['print', 6], ['camo', 3], ['dots', 3], ['paisley', 2], ['tiedye', 2], ['animal', 1]] as const);
  const bottomPattern = r() < 0.1 ? pick(r, ['stripes', 'checks', 'floral', 'camo', 'dots', 'animal'] as const) : 'plain';
  const skirt = fem ? pickW(r, [['none', 5], ['mini', 0.6], ['knee', 1], ['midi', 1], ['maxi', 0.5]] as const) : 'none';
  const legs = skirt !== 'none' ? 'shorts' : pickW(r, [['auto', 7], ['shorts', 1.4], ['knee', 0.5]] as const); // bare legs under a skirt
  const look: Look = {preset: 'none', frame, face, hair, top, bottom, shoes,
    hat: pickW(r, [['none', 30], ['cap', 3], ['beanie', 2.5], ['sunhat', 1], ['bucket', 1.2], ['bandana', 0.8], ['headband', 0.8], ['helmet', 0.4], ['brim', 1], ['headwrap', fem ? 1.2 : 0.3]] as const),
    glasses: pickW(r, [['none', older ? 4 : 10], ['round', 1.2], ['square', 1.2], ['shades', 0.8], ['aviator', 0.5], ['bold', 0.8]] as const),
    bag: pickW(r, [['none', 6], ['backpack', 2], ['satchel', 1.5]] as const), pattern, bottomPattern,
    sleeves: pickW(r, [['auto', 6], ['short', 1.8], ['long', 1], ['none', 0.6], ['elbow', 0.4]] as const),
    hem: pickW(r, [['auto', 9], ['crop', fem ? 0.8 : 0.1], ['tunic', 0.4]] as const), legs,
    feet: pickW(r, legs === 'shorts' ? [['shoes', 5], ['sandals', 1.5], ['bare', 0.2]] as const : [['shoes', 14], ['sandals', 0.6], ['bare', 0.1]] as const),
    legFit: pickW(r, [['regular', 7], ['slim', 1.2], ['wide', 1]] as const), skirt, overshirt: r() < 0.1 ? 'open' : 'none',
    shoulders, chest, hips, weight, faceWidth, faceLength, jaw, facialHair, beardLength, beard, hairTexture, hair2, hairTone,
    scarf: 'none', gloves: 'none', mask: 'none', jewellery: pickW(r, [['none', 8], ['earrings', fem ? 1.8 : 0.5], ['necklace', 0.6], ['both', fem ? 0.4 : 0]] as const), accessory: NO_ACCESSORIES.accessory,
    headSize, height, build, walkSpeed: 1.35,
    skin, hair1, brows: darken(hair1, 0.8), eyes: pick(r, EYES), top1, top2, bottom1: pick(r, BOTTOMS), shoes1: pick(r, SHOES), soles: pick(r, SOLES), accent: pick(r, ACCENT), gear: pick(r, GEAR)};
  if (r() < 0.06) { look.scarf = 'scarf'; look.accessory = pick(r, CLOTH); }
  return resolveLook(look);
}

// ---------- body records ----------

export const LOOK_MODEL = /^humanoid2-[0-9a-f]{16}$/;
/** The BODY-v1 record of a composed look: family humanoid, model = template key, params = compact look. */
export function lookBody(params: unknown): {family: 'humanoid'; model: string; params: Partial<Look>} {
  const look = resolveLook(params);
  return {family: 'humanoid', model: lookKey(look), params: compactLook(look)};
}
/** An owner's look request applied to a current body (PUT /v1/edge/body {look}): edits, a preset, or random.
 *  `{random: true, seed?}` draws a seeded look; any other keys are params edits over the current look. */
export function lookRequest(current: unknown, request: unknown, fallbackLook: unknown, randomSeed: () => number): {family: 'humanoid'; model: string; params: Partial<Look>} {
  if (!request || typeof request !== 'object' || Array.isArray(request)) throw new LookError('look must be an object');
  const r = request as Record<string, unknown>;
  if (r.random === true) {
    const keys = Object.keys(r).filter(k => k !== 'random' && k !== 'seed'); if (keys.length) throw new LookError('random takes only an optional seed');
    if (r.seed !== undefined && (typeof r.seed !== 'number' || !Number.isInteger(r.seed) || r.seed < 0 || r.seed > 0xffffffff)) throw new LookError('seed must be an integer 0..4294967295');
    return lookBody(appearanceFromSeed(r.seed === undefined ? randomSeed() : r.seed as number));
  }
  const cur = current && typeof current === 'object' && (current as {params?: unknown}).params ? (current as {params: unknown}).params : fallbackLook;
  return lookBody(editLook(cur, r));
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
export function paletteOf(look: Look, legacy?: Partial<Record<Slot, readonly number[]>>): {palette: Float32Array; pattern: number} {
  const c: Record<Slot, readonly number[]> = {
    skin: lin(look.skin), skinShade: lin(look.skin).map((v, i) => v * LEGACY_SKIN_SHADE[i]), hair: lin(look.hair1), hairShade: lin(look.hair1).map(v => v * 0.62),
    brows: lin(look.brows), eyes: lin(look.eyes), top1: lin(look.top1), top2: lin(look.top2), bottom: lin(look.bottom1), shoes: lin(look.shoes1), soles: lin(look.soles),
    accent: lin(look.accent), gear: lin(look.gear), gearDark: lin(look.gear).map(v => v * 0.35), lens: lin('#16191d'), spare: lin(look.accessory), // 'spare' (unused by every kit part) carries the accessory colour
    beard: lin(look.beard), hair2: lin(look.hair2)};
  if (look.preset !== 'none' && legacy) { for (const [k, v] of Object.entries(legacy)) if (v) c[k as Slot] = v; if (look.beard === look.hair1) c.beard = c.hair; if (look.hair2 === look.hair1) c.hair2 = c.hair; }
  // stubble is skin showing through short hair: a light shadow, the skin mixed about halfway toward the beard colour
  if (look.facialHair === 'stubble') c.beard = c.skin.map((v, i) => v * 0.48 + c.beard[i] * 0.52);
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
