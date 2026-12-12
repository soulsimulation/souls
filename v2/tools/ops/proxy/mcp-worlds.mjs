#!/usr/bin/env node
// The chat-app connector's worlds (K31 deploy, #6198): souls-mcp.service runs this before it starts, so the connector
// (the pinned client release's mcp/server.mjs --worlds, #7361) reaches each placed world's own gatewayd. It reads the placement's record
// (worlds.json, souls/world-routes/1: each world's `gateway` as http://<host>:<port>) and writes the connector's
// ({ "<slug>": "ws://<host>:<port>/v2/ws" }), an archived world left out, mode 0600, by rename. The host is loopback
// for a world on this machine, or the listed address of the machine its route names (#6537: the machines list and the
// one check are world-routes.mjs's); any other gateway is left out.
// The directory (pairing) and the site (news) are the connector's --origin, so they are not written.
//
//   node mcp-worlds.mjs <placement worlds.json> <connector worlds.json>
//
// The connector reads its file once at start: a world placed later is reached after the connector's next start (each
// release restarts it).
import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { isMain } from '../is-main.mjs';
import { dialOf, machinesOrProblem } from '../../origin/world-routes.mjs';

const SLUG = /^[a-z0-9][a-z0-9-]{0,62}$/;

/** The connector's worlds from the placement's record: each world not archived, where `dialOf` (world-machines.mjs)
 *  says its gateway is dialled: 127.0.0.1 for a world here, as before the machines list; its machine's listed address
 *  for a world on another listed machine. `machines` is readMachines' value (null: no list). */
export function connectorWorlds(routes, machines = null) {
  if (routes?.schema !== 'souls/world-routes/1' || !routes.worlds || Array.isArray(routes.worlds)) throw Error('world-routing-unconfigured');
  const out = {};
  for (const [slug, w] of Object.entries(routes.worlds).sort(([a], [b]) => a.localeCompare(b))) {
    if (!SLUG.test(slug) || w?.archived) continue;
    const to = dialOf(w, machines);
    if (to) out[slug] = `ws://${to.host}:${to.port}/v2/ws`;
  }
  return out;
}

if (isMain(import.meta.url)) {
  const [from, to] = process.argv.slice(2);
  if (!from || !to) { console.error('usage: mcp-worlds.mjs <placement worlds.json> <connector worlds.json>'); process.exit(2); }
  // A machines list that is present and wrong never stops the connector: it is named here, the worlds on this machine
  // are written as before, and a world that names a machine is left out until the list is fixed.
  const { machines, problem } = machinesOrProblem();
  if (problem) console.error(`mcp-worlds: machines-unconfigured: the machines list is refused (${problem}): worlds that name a machine are left out`);
  const worlds = connectorWorlds(JSON.parse(readFileSync(from, 'utf8')), machines);
  writeFileSync(`${to}.new`, `${JSON.stringify(worlds, null, 2)}\n`, { mode: 0o600 });
  renameSync(`${to}.new`, to);
  console.log(`mcp-worlds: ${Object.keys(worlds).length} worlds: ${Object.keys(worlds).join(' ')}`);
}
