// The seeded look (appearanceFromSeed: births, `body look --random`, and the look a Soul with none of its own wears)
// and an owner's look request, apart from look.ts so the page's first load carries none of their tables: a world page
// loads this chunk when it dresses a Soul with no look (v2-engine/take-bodies.ts seededLooksReady, #7620).
import {rng, HUMANOID_PARAMS, round, KIT_HAIR, HEADGEAR_FACES, CLASSIC, RECIPE_HAIR, values, NO_ACCESSORIES, resolveLook, lookBody, editLook, LookError, type Look} from './look.ts';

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
