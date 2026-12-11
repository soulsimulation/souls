// One list of what goes where (front-paths.json), and every copy of it held to it: the two front-door files
// (soul-game-moved.caddy, production's; soul-game.caddy, the local world's), today's launcher's AGENT_PATH and
// DIRECTORY_WORLD_ROUTES (tools/world-launcher/cutover.mjs) and the viewers' origin's routes (v2/tools/origin/world-routes.mjs). Plain text
// reads; no Caddy needed.
//   node --test v2/tools/ops/proxy/front-paths.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const HERE = new URL('./', import.meta.url).pathname, REPO = join(HERE, '../../../..');
const PATHS = JSON.parse(readFileSync(join(HERE, 'front-paths.json'), 'utf8'));
const read = (p) => readFileSync(join(REPO, p), 'utf8');
const FILES = { 'soul-game-moved.caddy': read('v2/tools/ops/proxy/soul-game-moved.caddy'), 'soul-game.caddy': read('v2/tools/ops/proxy/soul-game.caddy') };
const sorted = (a) => [...a].sort();
/** The one match of `re` in `text` (group 1), or a failure naming where it was looked for. */
const one = (text, re, where) => {
  const all = [...text.matchAll(new RegExp(re.source, `${re.flags.replace('g', '')}g`))];
  assert.equal(all.length, 1, `${where}: expected one ${re}, found ${all.length}`);
  return all[0][1];
};
/** The alternatives of a top-level `(a|b|c)` group, split where the parentheses are balanced. */
const alternatives = (group) => {
  const out = [];
  let depth = 0, cur = '';
  for (const ch of group) {
    if (ch === '(' || ch === '[' || ch === '{') depth++;
    if (ch === ')' || ch === ']' || ch === '}') depth--;
    if (ch === '|' && depth === 0) { out.push(cur); cur = ''; } else cur += ch;
  }
  return [...out, cur];
};

test('the gateway\'s agent paths: both front-door files, the launcher\'s AGENT_PATH and the origin\'s routes', () => {
  const want = sorted(PATHS.gateway.paths);
  // production's file: the (moved-gateway) snippet
  const moved = one(FILES['soul-game-moved.caddy'], /^\s*@gateway-\{args\[0\]\} path_regexp \^\/w\/\{args\[0\]\}\/v2\/\((.*)\)\$$/m, 'soul-game-moved.caddy (moved-gateway)');
  assert.deepEqual(sorted(alternatives(moved)), want, 'soul-game-moved.caddy\'s agent paths differ from front-paths.json');
  // the local world's file: @agents
  const local = one(FILES['soul-game.caddy'], /^\s*@agents path_regexp agents \^\/w\/\(\[a-z0-9\]\[a-z0-9-\]\{0,62\}\)\/v2\/\((.*)\)\$$/m, 'soul-game.caddy @agents');
  assert.deepEqual(sorted(alternatives(local)), want, 'soul-game.caddy\'s agent paths differ from front-paths.json');
  // today's launcher, which relays a world's agent paths when the front door has no line for it
  const launcher = one(read('tools/world-launcher/cutover.mjs'), /^const AGENT_PATH = \/\^\\\/v2\\\/\((.*)\)\$\/;$/m, 'cutover.mjs AGENT_PATH');
  assert.deepEqual(sorted(alternatives(launcher.replaceAll('\\/', '/'))), want, 'cutover.mjs AGENT_PATH differs from front-paths.json');
  // the viewers' origin: the paths it relays to a world's gateway
  const origin = read('v2/tools/origin/world-routes.mjs');
  const constants = new Map([...origin.matchAll(/^const (\w+) = '([^']+)';$/gm)].map((m) => [m[1], m[2]]));
  const quoted = (list) => list.split(',').map((item) => {
    const word = item.trim(), literal = /^'([^']+)'$/.exec(word)?.[1];
    const value = literal ?? constants.get(word);
    assert.ok(value, `world-routes.mjs: unresolved route ${word}`);
    return value;
  });
  const posts = quoted(one(origin, /^const CREATOR_POSTS = \[(.*)\];$/m, 'world-routes.mjs CREATOR_POSTS'));
  const served = quoted(one(origin, /if \(!\[(.*), \.\.\.CREATOR_POSTS\]\.includes\(path\) && !UPLOAD\.test\(path\)\) return null;/, 'world-routes.mjs\'s served paths'));
  const upload = one(origin, /^const UPLOAD = \/\^\\\/v2\\\/(.*)\$\/;$/m, 'world-routes.mjs UPLOAD').replaceAll('\\/', '/');
  const gateway = [...served, ...posts].filter((p) => p.startsWith('/v2/')).map((p) => p.slice('/v2/'.length));
  assert.deepEqual(sorted([...gateway, upload]), want, 'world-routes.mjs\'s gateway paths differ from front-paths.json');
});

test('both front doors route bare upload listing and hash items, but not a trailing slash or malformed hash', () => {
  const hash = `1220${'ab'.repeat(32)}`;
  for (const [name, text] of Object.entries(FILES)) {
    const pattern = one(text, /^\s*@(?:gateway-\{args\[0\]\}|agents) path_regexp (?:agents )?(\S+)$/m, name).replaceAll('{args[0]}', 'sample');
    const route = new RegExp(pattern);
    for (const suffix of ['uploads', `uploads/${hash}`]) assert.ok(route.test(`/w/sample/v2/${suffix}`), `${name}: ${suffix}`);
    for (const suffix of ['uploads/', 'uploads/abc', `uploads/${hash}/`, `uploads/${hash}/extra`]) assert.ok(!route.test(`/w/sample/v2/${suffix}`), `${name}: refuses ${suffix}`);
  }
});

test('the connector\'s pattern: both front-door files', () => {
  for (const [name, text] of Object.entries(FILES)) {
    assert.equal(one(text, /^\s*@mcp path_regexp mcp (\S+)$/m, `${name} @mcp`), PATHS.connector.pattern, `${name}'s connector pattern differs from front-paths.json`);
  }
});

test('the directory\'s paths: the agent\'s and the world routes the same in both files, the accounts each file\'s own', async () => {
  // #6340: the world routes are today's launcher's relay list too
  const { DIRECTORY_WORLD_ROUTES } = await import(join(REPO, 'tools/world-launcher/cutover.mjs'));
  assert.deepEqual(sorted(DIRECTORY_WORLD_ROUTES), sorted(PATHS.directory.worlds.paths), 'cutover.mjs DIRECTORY_WORLD_ROUTES differs from front-paths.json');
  for (const [name, text] of Object.entries(FILES)) {
    const paths = one(text, /^\s*@pairing path (.*)$/m, `${name} @pairing`).trim().split(/\s+/);
    const agent = paths.filter((p) => p.startsWith('/v1/pair/') || p.startsWith('/v1/agent/'));
    assert.deepEqual(sorted(agent), sorted(PATHS.directory.agent), `${name}'s directory agent paths differ from front-paths.json`);
    const worlds = paths.filter((p) => p.startsWith('/v1/worlds'));
    assert.deepEqual(sorted(worlds), sorted(PATHS.directory.worlds.paths), `${name}'s directory world routes differ from front-paths.json (directory.worlds)`);
    assert.deepEqual(sorted(paths.filter((p) => !agent.includes(p) && !worlds.includes(p))), sorted(PATHS.directory.site[name]), `${name}'s other directory paths differ from front-paths.json (directory.site)`);
    // the directory counts its limits per visitor: the visitor's address, replaced (#6584)
    const rest = text.slice(text.indexOf('handle @pairing {') + 1), block = rest.slice(0, rest.search(/\n\s*(@|handle)/));
    assert.match(block, /header_up X-Forwarded-For \{client_ip\}/, `${name}: the directory is not given the visitor's address`);
  }
});

test('the origin\'s paths and the launcher\'s stamp: both files', () => {
  assert.deepEqual(sorted(PATHS.origin.paths), sorted(['/s/*', '/w/<slug>/v1/bootstrap']), 'front-paths.json: the origin\'s families changed; update this test and every file together');
  const bootstrap = {
    'soul-game-moved.caddy': /@bootstrap-\{args\[0\]\} path \/w\/\{args\[0\]\}\/v1\/bootstrap\n\s*handle @bootstrap-\{args\[0\]\} \{\n(\s*header [^\n]*\n)*\s*reverse_proxy localhost:7320 /,
    'soul-game.caddy': /@bootstrap path_regexp bootstrap \^\/w\/\(\[a-z0-9\]\[a-z0-9-\]\{0,62\}\)\/v1\/bootstrap\$\n\s*handle @bootstrap \{[\s\S]*?handle @active \{\n(\s*header [^\n]*\n)*\s*reverse_proxy localhost:7320 /,
  };
  for (const [name, text] of Object.entries(FILES)) {
    assert.match(text, /^\s*handle_path \/s\/\* \{\n\s*header X-Souls-System v2\n\s*reverse_proxy localhost:7320\b/m, `${name}: /s/* is not the origin's`);
    assert.match(text, bootstrap[name], `${name}: a world's /v1/bootstrap is not the origin's`);
    // the last handle, today's launcher, says which system answered
    const tail = text.slice(text.lastIndexOf('\thandle {') >= 0 ? text.lastIndexOf('\thandle {') : text.lastIndexOf('  handle {'));
    assert.match(tail, /^\s*handle \{\n\s*header X-Souls-System today\n/, `${name}: the launcher's answers are not stamped X-Souls-System today`);
  }
  assert.match(read('v2/tools/origin/world-routes.mjs'), /\['\/v1\/bootstrap', /, 'world-routes.mjs no longer serves /v1/bootstrap');
});

test('production\'s file names no world: one @@WORLD_LINES@@ line, filled at install', () => {
  const text = FILES['soul-game-moved.caddy'];
  assert.doesNotMatch(text, /^\s*import moved-(world|gateway) [a-z]/m);
  assert.equal(text.match(/^\s*@@WORLD_LINES@@\s*$/gm)?.length, 1);
  // and both files refuse framing by other sites, as defaults
  for (const [name, t] of Object.entries(FILES)) {
    assert.match(t, /\?X-Frame-Options SAMEORIGIN/, name);
    assert.match(t, /\?Content-Security-Policy "frame-ancestors 'self'"/, name);
  }
});

// #7079: production's front door serves files only from the live release, which each release writes; /mars-assets is
// not its own rule: `import blobs` answers a name staged in the blobs folder (activate.sh's blobs-follow restages it from
// the release), and today's launcher every other from the release's mars-web. A folder put by hand never serves it.
test('production\'s file serves files only from the live release, and leaves /mars-assets to the blobs folder and the launcher', () => {
  const code = FILES['soul-game-moved.caddy'].split('\n').filter((l) => !/^\s*#/.test(l)).join('\n');
  const roots = [...code.matchAll(/^\s*root\s+(?:\*\s+)?(\/\S+)/gm)].map((m) => m[1]);
  assert.ok(roots.length > 0, 'soul-game-moved.caddy serves no file: the test no longer reads it');
  for (const r of roots) assert.match(r, /^\/srv\/sim-worlds\/production\//, `soul-game-moved.caddy serves files from ${r}, a folder no release writes`);
  assert.doesNotMatch(code, /mars-assets/, 'soul-game-moved.caddy routes /mars-assets itself');
  assert.match(code, /^\s*import blobs$/m, 'soul-game-moved.caddy no longer imports the blobs folder\'s rules');
});
