// #6424: a person with only a chat app has a door in New Soul, behind SIM_CHAT_APP_DOOR, and nothing promises it before
// it works: with the switch off (until #6242 passes on the real address) no page names a chat app as a way in.
import test from 'node:test'; import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { renderToStaticMarkup } from 'react-dom/server';
import { NewSoulDialog } from './BringAgent.tsx';
import { CHAT_APP_DOOR, ChatAppDoor, chatAppAddress } from './ChatAppDoor.tsx';

const WORLD = 'https://sim.example/w/eden';
const CHAT = /chat ?app|chatgpt|claude\.ai|connector/i;

test('the switch is off unless the build sets it, and the New Soul dialog then names no chat app', () => {
  assert.equal(CHAT_APP_DOOR, false);
  const html = renderToStaticMarkup(<NewSoulDialog worldUrl={WORLD} worldName="Eden" onClose={() => {}}/>);
  assert.match(html, /Copy prompt/);
  assert.doesNotMatch(html, CHAT);
});

test('the door: one choice under the line, closed at first; open, the world\'s /mcp, three clicks and what it cannot do', () => {
  assert.equal(chatAppAddress(WORLD + '/'), `${WORLD}/mcp`);
  const shut = renderToStaticMarkup(<ChatAppDoor worldUrl={WORLD}/>);
  assert.match(shut, /aria-expanded="false"[^>]*>I use a chat app/);
  assert.doesNotMatch(shut, /\/mcp/);
  const open = renderToStaticMarkup(<ChatAppDoor worldUrl={WORLD} open/>);
  assert.ok(open.includes(`<code>${WORLD}/mcp</code>`), 'the address to add');
  assert.equal(open.match(/<li>/g)?.length, 3, 'three steps');
  assert.match(open, /add a custom connector[\s\S]*Approve[\s\S]*Always allow/);
  assert.match(open, /Your Soul acts only when you write to it\./);
  assert.doesNotMatch(open, /download|node |soul\.mjs/i, 'no download and no command');
});

test('no public page names a chat app as a way in while the switch is off: the site docs and the page shell', () => {
  const root = new URL('../../../', import.meta.url).pathname;
  const files = (d: string): string[] => readdirSync(d).flatMap((f) => { const p = join(d, f); return statSync(p).isDirectory() ? files(p) : p.endsWith('.md') ? [p] : []; });
  const pages = [...files(join(root, 'docs/site')), join(root, 'apps/web/index.html')];
  const naming = pages.filter((p) => CHAT.test(readFileSync(p, 'utf8')));
  assert.deepEqual(naming.map((p) => p.slice(root.length)), []);
});
