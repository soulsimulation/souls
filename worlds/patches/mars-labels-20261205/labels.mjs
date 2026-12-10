#!/usr/bin/env node
// The owner's names for Mars (K19, #6070), applied to any Mars world by its creator: the named places (K14's
// `name-place`), the labelled part (K15's `label`) and the words on rows the world already has (`about`), as listed in
// labels.json beside this file. Run it in the creator's home, as the creator's own `souls-god` runs:
//
//   SOULS_HOME=<the creator's home> node worlds/patches/mars-labels-20261205/labels.mjs [--dry-run] [--god <souls-god.mjs>]
//
// Every thing is found by its template name on the creator's copy (`describe`): `<thing>`, or `<building>/<thing>`
// for a thing under that building. A name that matches nothing or several things is reported and skipped, never
// guessed. A place or part whose name a place or part of the world already has is `already` and left as it is (a
// second run sends nothing new for them; a row's aliases are set again, to the same words). A row the world already has keeps its title: the owner's name for it
// goes first among its aliases, after which come the draft's aliases and the template's own name, and its description
// is set only where it has none (K17's words from the template stay). `--dry-run` checks every command on the copy
// (`check`) and sends nothing. One JSON line per label, then the counts; exit 1 if any was refused or unresolved.
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { pinnedClient } from '../../../tools/lib/pinned-client.mjs';

const here = dirname(fileURLToPath(import.meta.url));
export const LABELS = JSON.parse(readFileSync(join(here, 'labels.json'), 'utf8'));
const plain = (k) => String(k ?? '').split('@')[0];
const isFloor = (n) => /:floor$/.test(plain(n?.kind));
const last = (path) => String(path).split('/').at(-1);

/** The node a template name (`thing` or `building/thing`) names on `nodes` (describe's), or why not. */
export function resolveName(nodes, path) {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const parts = String(path).split('/'), name = parts.at(-1), under = parts.length > 1 ? parts.slice(0, -1).join('/') : null;
  // A room or window has no template name of its own beyond its words; `kitchen/window` names it by its kind.
  const named = nodes.filter((n) => n.name === name || (!n.name && plain(n.kind).replace(/^.*:/, '') === name));
  const within = (n, b) => { for (let x = byId.get(n.parent); x; x = byId.get(x.parent)) if (x.name === b) return true; return false; };
  const hits = under ? named.filter((n) => within(n, under)) : named;
  if (hits.length === 1) return { id: hits[0].id, node: hits[0] };
  return hits.length ? { status: 'ambiguous', choices: hits.map((n) => n.id) } : { status: 'unresolved' };
}

/** The words of each command for `entry`, one label of labels.json, on `nodes`: `{args}` or `{status}` and why. */
export function commandOf(kind, entry, nodes) {
  const ids = (list) => {
    const got = list.map((p) => [p, resolveName(nodes, p)]), bad = got.filter(([, r]) => !r.id);
    return bad.length ? { status: bad[0][1].status, detail: bad.map(([p, r]) => `${p}: ${r.status}`).join('; ') } : { ids: got.map(([, r]) => r.id) };
  };
  const words = [...(entry.aliases ?? []).flatMap((a) => ['--alias', a]), ...(entry.what ? ['--what', entry.what] : [])];
  if (kind === 'place') {
    const same = nodes.find((n) => plain(n.kind) === 'eden:place' && n.name === entry.name);
    if (same) return { status: 'already', id: same.id };
    if (entry.around) {
      const r = ids(entry.around);
      if (!r.ids) return r;
      return { args: ['name-place', entry.name, '--around', ...r.ids, ...(entry.pad !== undefined ? ['--pad', String(entry.pad)] : []), ...words] };
    }
    const b = resolveName(nodes, entry.in);
    if (!b.id) return { status: b.status, detail: `${entry.in}: ${b.status}` };
    return { args: ['name-place', entry.name, '--rect', entry.rect.join(','), '--in', b.id, ...(entry.level !== undefined ? ['--level', String(entry.level)] : []), ...words] };
  }
  if (kind === 'part') {
    const same = nodes.find((n) => plain(n.kind) === 'eden:part' && n.name === entry.name);
    if (same) return { status: 'already', id: same.id };
    // Where one stands to use it: `step` metres from the thing it is near, in that thing's parent's frame, facing it.
    const near = resolveName(nodes, entry.near);
    if (!near.id) return { status: near.status, detail: `${entry.near}: ${near.status}` };
    const n = near.node, at = n.at.map((v, i) => Math.round((v + entry.step[i]) * 1000) / 1000);
    const yaw = Math.atan2(-entry.step[0], -entry.step[2]);
    return { args: ['label', entry.name, '--at', at.join(','), '--in', n.parent, '--yaw', String(Math.round(yaw * 1000) / 1000),
      '--box', entry.box.join(','), '--ahead', String(entry.ahead), ...(entry.as ? ['--as', entry.as] : []), ...words] };
  }
  // A row this file titled on an earlier run is found by that title.
  let r = resolveName(nodes, entry.node);
  if (!r.id && entry.title) r = resolveName(nodes, [...String(entry.node).split('/').slice(0, -1), entry.title].join('/'));
  if (!r.id) return { status: r.status, detail: `${entry.node}: ${r.status}`, ...(r.choices ? { choices: r.choices } : {}) };
  const aliases = [];
  const seen = new Set();
  for (const a of [entry.title_as_alias, ...(entry.aliases ?? []), r.node.name ?? null]) if (a && !seen.has(a.toLowerCase())) { seen.add(a.toLowerCase()); aliases.push(a); }
  return { id: r.id, args: ['about', r.id, ...aliases.flatMap((a) => ['--alias', a])], title: entry.title, what: entry.what };
}

function main(argv, served) {
  const dry = argv.includes('--dry-run');
  const gi = argv.indexOf('--god');
  const god = gi >= 0 ? resolve(argv[gi + 1]) : served;
  const call = (args) => {
    const r = spawnSync(process.execPath, [god, ...(dry && !['describe', 'status'].includes(args[0]) ? ['check'] : []), ...args], { encoding: 'utf8', env: process.env });
    const line = String(r.stdout).trim().split('\n').at(-1);
    try { return JSON.parse(line); } catch { return { ok: false, code: 'no-answer', detail: `${String(r.stderr).trim().slice(-300) || line}` }; }
  };
  // The creator's daemon may have just started: its copy must be current before names are looked up on it.
  for (let i = 0; i < 60 && !(call(['status']).connected === true); i++) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 1000);
  const described = call(['describe']);
  if (!described.ok) { console.log(JSON.stringify({ status: 'refused', step: 'describe', answer: described })); process.exit(1); }
  const nodes = described.nodes;
  const counts = {};
  const say = (o) => { counts[o.status] = (counts[o.status] ?? 0) + 1; console.log(JSON.stringify(o)); };
  const sent = (label, a) => (a.ok ? 'applied' : 'refused');
  for (const [kind, list] of [['place', LABELS.places], ['part', LABELS.parts], ['about', LABELS.about]]) {
    for (const entry of list) {
      const label = entry.name ?? entry.node, c = commandOf(kind, entry, nodes);
      if (!c.args) { say({ label, kind, ...c }); continue; }
      const a = call(c.args);
      const id = a.place?.id ?? a.part?.id ?? c.id;
      const out = { label, kind, status: dry ? (a.ok ? 'ready' : 'refused') : sent(label, a), ...(id ? { id } : {}), ...(a.ok ? {} : { code: a.code, detail: a.detail ?? a.fix }) };
      // Where it went, for the owner's look: a place's outline (m), building, storey and how much it holds; a part's spot.
      if (a.place) Object.assign(out, { outline: a.place.outline, ...(a.place.in ? { in: a.place.in } : {}), ...(a.place.level !== undefined ? { level: a.place.level } : {}), holds: a.place.holds?.count });
      if (a.part) Object.assign(out, { part: a.part });
      if (a.ok && kind === 'about') {
        // A title or a description only where the row has none: the world's own words, or another creator's, stay.
        const fields = call(['describe', c.id]).fields ?? {};
        const more = [...(c.title && fields['4'] === undefined ? ['--title', c.title] : []), ...(c.what && fields['106'] === undefined ? ['--what', c.what] : [])];
        if (more.length) {
          const b = call(['about', c.id, ...more]);
          if (!b.ok) Object.assign(out, { status: 'refused', code: b.code, detail: b.detail ?? b.fix });
        }
      }
      say(out);
    }
  }
  for (const n of LABELS.not_applied) say({ label: n.name, status: 'not-applied', detail: n.why });
  console.log(JSON.stringify({ done: true, dry, counts }));
  process.exit(counts.refused || counts.unresolved || counts.ambiguous ? 1 : 0);
}

// without --god: the creator's command of the client people are served (v2/client/release.json; #7364)
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const argv = process.argv.slice(2);
  main(argv, argv.includes('--god') ? null : join((await pinnedClient()).src, 'creator/souls-god.mjs'));
}
