#!/usr/bin/env node
// The look catalogue (#7428): every core/humanoid@2 setting with its range and what it looks like, and the colour
// names, as markdown generated from the def (HUMANOID_PARAMS) and the `*_DESCRIPTIONS` maps the look modules export
// (HAIR_DESCRIPTIONS and the like: `<PARAM>_DESCRIPTIONS` is {value: one line}, or {param: {value: one line}}).
// A `PARAM_DESCRIPTIONS` export ({param: one line}) overrides the cues below. Generated, never hand-kept.
//
//   node tools/humanoid/look-catalogue.mjs                  prints the catalogue
//   node tools/humanoid/look-catalogue.mjs --write <file>   replaces the text between the file's catalogue markers
import {existsSync, readFileSync, writeFileSync} from 'node:fs';
import {dirname, join} from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';

const HUMANOID = join(dirname(fileURLToPath(import.meta.url)), '../../apps/web/src/humanoid');
const START = '<!-- catalogue:start -->', END = '<!-- catalogue:end -->';

const look = await import(pathToFileURL(join(HUMANOID, 'look.ts')).href);
// Every module that may export descriptions; each is optional (it may not exist yet, or not load in node).
const modules = [look];
for (const file of ['hair.ts', 'hair-long.ts', 'garments.ts', 'props.ts', 'compose.ts']) {
  if (!existsSync(join(HUMANOID, file))) continue;
  try { modules.push(await import(pathToFileURL(join(HUMANOID, file)).href)); } catch (e) { console.error(`look-catalogue: ${file} not read (${e.message.split('\n')[0]})`); }
}
const camel = (s) => s.toLowerCase().replace(/_([a-z])/g, (_, c) => c.toUpperCase());
const maps = new Map(); // camel name → map
for (const m of modules) for (const [name, v] of Object.entries(m)) if (/_DESCRIPTIONS$/.test(name) && v && typeof v === 'object') { const k = camel(name.replace(/_DESCRIPTIONS$/, '')); maps.set(k, {...maps.get(k), ...v}); } // two modules may describe one param (hair.ts, hair-long.ts)

/** What each setting is, where no `PARAM_DESCRIPTIONS` export says. */
const CUES = {
  preset: 'a whole classic look; keep none and set the parts', frame: 'body frame: masc is broader at the shoulders, fem narrower with curvier hips',
  height: 'standing height, metres', weight: '1 an average adult, 1.15 a little heavy, 1.3 overweight, 1.5 very heavy; below 1 slim (0.85 thin)', build: 'overall girth, thin to broad',
  shoulders: 'shoulder width', chest: 'chest girth', hips: 'hip girth', headSize: 'head size against the body (drawn only)',
  face: 'head model; open, pierced and soft are plain faces, the others are costume heads', faceWidth: 'width of the whole head', faceLength: 'length of the whole head',
  jaw: 'narrow and pointed (low) to broad and square (high)', skin: 'skin colour', eyes: 'iris colour', brows: 'eyebrow colour',
  hair: 'head hair style', hairTexture: 'straight, wavy, curly or coily', hair1: 'hair colour', hair2: 'second hair colour; follows hair1 unless set', hairTone: 'where hair2 goes: solid (nowhere), tips, roots, streaks or top', facialHair: 'facial hair style',
  beardLength: 'beard length: 0 short and boxed, 0.35 medium, 1 to the chest', beard: 'beard and moustache colour; follows hair1 unless set',
  glasses: 'glasses (frames in accent)', hat: 'headwear (in gear)', top: 'top garment', bottom: 'trousers, shorts or skirt base', shoes: 'footwear',
  sleeves: 'sleeve length over the top', hem: 'where the top ends', legs: 'trouser length', legFit: 'trouser width', skirt: 'skirt or dress length', overshirt: 'an open shirt or cardigan over the top, in top2',
  feet: 'shoes, sandals or bare feet', scarf: 'a scarf (in accessory)', gloves: 'gloves', mask: 'a face mask (in accessory)', jewellery: 'earrings, necklace or both', bag: 'a bag (in gear)',
  top1: 'main colour of the top', top2: 'second colour of the top: trim, the shirt under a jacket', bottom1: 'trousers or skirt colour', shoes1: 'shoe colour', soles: 'sole colour',
  pattern: 'pattern on the top, in top2 over top1', bottomPattern: 'pattern on the trousers or skirt', accent: 'glasses frames and small metal details',
  gear: 'hat and bag colour', accessory: 'scarf and mask colour', walkSpeed: 'walking speed, metres a second (not seen in a photo: leave it)',
};
for (const m of modules) if (m.PARAM_DESCRIPTIONS) Object.assign(CUES, m.PARAM_DESCRIPTIONS);
/** The procedure's groups, in its order; a setting in none of them is listed under Other. */
const GROUPS = [
  ['Frame, height and body', ['frame', 'height', 'weight', 'build', 'shoulders', 'chest', 'hips', 'headSize']],
  ['Face shape', ['face', 'faceWidth', 'faceLength', 'jaw']],
  ['Skin and eyes', ['skin', 'eyes', 'brows']],
  ['Hair', ['hair', 'hairTexture', 'hair1']],
  ['Facial hair', ['facialHair', 'beardLength', 'beard']],
  ['Glasses and hat', ['glasses', 'hat']],
  ['Clothes', ['top', 'bottom', 'shoes', 'sleeves', 'hem', 'legs', 'legFit', 'skirt', 'feet', 'scarf', 'gloves', 'mask', 'jewellery', 'bag']],
  ['Colours and patterns', ['top1', 'top2', 'bottom1', 'shoes1', 'soles', 'pattern', 'bottomPattern', 'accent', 'gear', 'accessory']],
];

const P = look.HUMANOID_PARAMS;
/** A value's one line: the map named for the setting, a map keyed by setting, or one named for its suffix (pattern for bottomPattern). */
function describe(param, value) {
  const named = maps.get(param) ?? [...maps].find(([k]) => param.toLowerCase().endsWith(k.toLowerCase()))?.[1];
  if (named && typeof named[value] === 'string') return named[value];
  for (const m of maps.values()) if (m[param] && typeof m[param] === 'object' && typeof m[param][value] === 'string') return m[param][value];
  if (param === 'face' && look.HEADGEAR_FACES?.has(value)) return 'own headgear: no hat or glasses';
  return '';
}
const num = (v) => (Number.isInteger(v) ? v.toFixed(1) : String(v));
const colourSet = (k) => Object.entries(look.COLOR_NAMES).find(([, names]) => names === look.colorNamesOf(k))[0];
function line(k) {
  const f = P[k], cue = CUES[k] ? `: ${CUES[k]}` : '';
  if (f.type === 'number') return `- ${k}${cue}. ${num(f.min)} to ${num(f.max)}, default ${num(f.default)}.`;
  if (f.type === 'color') return `- ${k}${cue}. A colour: ${/^[aeiou]/.test(colourSet(k)) ? 'an' : 'a'} ${colourSet(k)} name or #rrggbb, default ${f.default}.`;
  if (f.type === 'enum') return `- ${k}${cue}. Default ${f.default}. ${f.values.map((v) => { const d = describe(k, v); return d ? `${v} (${d})` : v; }).join(', ')}.`;
  return `- ${k}${cue}. ${f.type}, default ${JSON.stringify(f.default)}.`;
}

const listed = new Set(GROUPS.flatMap(([, ks]) => ks));
const out = ['## Settings', ''];
for (const [title, keys] of [...GROUPS, ['Other', Object.keys(P).filter((k) => !listed.has(k))]]) {
  const present = keys.filter((k) => Object.hasOwn(P, k));
  if (present.length) out.push(`### ${title}`, ...present.map(line), '');
}
out.push('## Colour names', '');
for (const [set, names] of Object.entries(look.COLOR_NAMES)) {
  const keys = Object.entries(P).filter(([k, f]) => f.type === 'color' && look.colorNamesOf(k) === names).map(([k]) => k);
  out.push(`- ${set} (${keys.join(', ')}): ${Object.keys(names).join(', ')}.`);
}
const catalogue = out.join('\n').trimEnd() + '\n';

const at = process.argv.indexOf('--write');
if (at < 0) process.stdout.write(catalogue);
else {
  const file = process.argv[at + 1];
  if (!file) throw new Error('--write <file>');
  const text = readFileSync(file, 'utf8'), a = text.indexOf(START), b = text.indexOf(END);
  if (a < 0 || b < a) throw new Error(`${file} has no ${START} ... ${END}`);
  writeFileSync(file, text.slice(0, a + START.length) + '\n' + catalogue + text.slice(b));
  console.error(`look-catalogue: ${Buffer.byteLength(catalogue)} bytes written into ${file}`);
}
