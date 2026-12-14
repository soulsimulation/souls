// #8249: a player's seat faces what it plays. A body that sits in a slot faces the thing's +z turned by the slot's
// `yaw_mdeg` (sim::slots `sat_facing`), so a stool, bench or chair a player takes on the far side of its thing names the
// turn that faces it in: a drummer faces the kit, a pianist the keys, a card player the table. Read from every entry
// with a `player` link, so a new instrument or game is checked when it is added.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readdirSync, readFileSync} from 'node:fs';
import {join} from 'node:path';
import {KINDS_DIR} from './check.mjs';

const entries = (dir) => readdirSync(dir, {withFileTypes: true}).flatMap((d) =>
  d.isDirectory() ? entries(join(dir, d.name)) : d.name.endsWith('.json') ? [join(dir, d.name)] : []);

/** Each sitting place of a thing players play, with how far ahead of its sitter the thing's middle lies (mm). */
function playerSeats() {
  const out = [];
  for (const file of entries(KINDS_DIR)) {
    const entry = JSON.parse(readFileSync(file, 'utf8'));
    if (!entry.links?.player) continue;
    for (const [name, slot] of Object.entries(entry.slots ?? {})) {
      if (slot.admits !== 'body' || slot.posture !== 'sit' || !slot.at_mm) continue;
      const yaw = (slot.yaw_mdeg ?? 0) / 1000 * Math.PI / 180, [x, , z] = slot.at_mm;
      // the sitter faces (sin yaw, cos yaw) on the level; the thing's middle is at its origin
      const ahead = -x * Math.sin(yaw) - z * Math.cos(yaw), off = Math.hypot(x, z);
      out.push({kind: entry.kind, name, ahead, off});
    }
  }
  return out;
}

test('a player sat off a thing\'s middle faces the thing', () => {
  const seats = playerSeats();
  for (const kind of ['eden:drum_kit', 'eden:piano', 'eden:card_table']) assert.ok(seats.some((s) => s.kind === kind), kind);
  const away = seats.filter((s) => s.off > 100 && s.ahead < s.off * 0.7).map((s) => `${s.kind} ${s.name}`);
  assert.deepEqual(away, []);
});
