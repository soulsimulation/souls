#!/usr/bin/env node
// The chat-app connector's worlds (K31 deploy, #6198): souls-mcp.service runs this before it starts, so the connector
// (v2/client/src/mcp/server.mjs --worlds) reaches each placed world's own gatewayd on loopback. It reads the
// placement's record (worlds.json, souls/world-routes/1: each world's `gateway` as http://127.0.0.1:<port>) and writes
// the connector's ({ "<slug>": "ws://127.0.0.1:<port>/v2/ws" }), an archived world left out, mode 0600, by rename.
// The directory (pairing) and the site (news) are the connector's --origin, so they are not written.
//
//   node mcp-worlds.mjs <placement worlds.json> <connector worlds.json>
//
// The connector reads its file once at start: a world placed later is reached after the connector's next start (each
// release restarts it).
import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { isMain } from '../is-main.mjs';

const SLUG = /^[a-z0-9][a-z0-9-]{0,62}$/;

/** The connector's worlds from the placement's record: each world not archived whose gateway is on loopback. */
export function connectorWorlds(routes) {
  if (routes?.schema !== 'souls/world-routes/1' || !routes.worlds || Array.isArray(routes.worlds)) throw Error('world-routing-unconfigured');
  const out = {};
  for (const [slug, w] of Object.entries(routes.worlds).sort(([a], [b]) => a.localeCompare(b))) {
    if (!SLUG.test(slug) || w?.archived) continue;
    let u;
    try { u = new URL(w.gateway); } catch { continue; }
    if (u.protocol !== 'http:' || !['127.0.0.1', 'localhost'].includes(u.hostname) || !u.port) continue;
    out[slug] = `ws://127.0.0.1:${u.port}/v2/ws`;
  }
  return out;
}

if (isMain(import.meta.url)) {
  const [from, to] = process.argv.slice(2);
  if (!from || !to) { console.error('usage: mcp-worlds.mjs <placement worlds.json> <connector worlds.json>'); process.exit(2); }
  const worlds = connectorWorlds(JSON.parse(readFileSync(from, 'utf8')));
  writeFileSync(`${to}.new`, `${JSON.stringify(worlds, null, 2)}\n`, { mode: 0o600 });
  renameSync(`${to}.new`, to);
  console.log(`mcp-worlds: ${Object.keys(worlds).length} worlds: ${Object.keys(worlds).join(' ')}`);
}
