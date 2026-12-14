// #6424: a person with only a chat app has a door in New Soul, and nothing promises it before it works. The door is on
// unless the build says SIM_CHAT_APP_DOOR=0; with it off, no served page may name a chat app as a way in.
// A2: `node --test` passes with the switch on; `SIM_CHAT_APP_DOOR=0 node --test` fails on every page that names one.
import test from 'node:test'; import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { renderToStaticMarkup } from 'react-dom/server';
import { NewSoulDialog } from './BringAgent.tsx';
import { CHAT_APP_DOOR, CHATGPT_PLUGINS, ChatAppDoor, chatAppAddress, claudeInstallLink } from './ChatAppDoor.tsx';
import { chatAppDoorOn } from './chat-app-door-switch.ts';

const WORLD = 'https://sim.example/w/eden';
const CHAT = /chat ?app|chatgpt|claude\.ai|connector/i;
const ROOT = new URL('../../../', import.meta.url).pathname;
const md = (d: string): string[] => readdirSync(d).flatMap((f) => { const p = join(d, f); return statSync(p).isDirectory() ? md(p) : p.endsWith('.md') && f !== 'WRITING.md' ? [p] : []; });
const dialog = () => renderToStaticMarkup(<NewSoulDialog worldUrl={WORLD} worldName="Eden" onClose={() => {}}/>);
/** The served pages that could name a chat app: the site docs, the page shell and the New Soul dialog. */
const servedPages = (): [string, string][] => [
  ...[...md(join(ROOT, 'docs/site')), join(ROOT, 'apps/web/index.html')].map((p): [string, string] => [p.slice(ROOT.length), readFileSync(p, 'utf8')]),
  ['New Soul dialog', dialog()],
];
/** Step 3's rule: with the door off, a page that names a chat app is a promise before it works. */
const promisingPages = (pages: [string, string][], doorOn: boolean) => doorOn ? [] : pages.filter(([, text]) => CHAT.test(text)).map(([name]) => name);

test('the switch is on unless the build says SIM_CHAT_APP_DOOR=0, and the tests read the same rule', () => {
  assert.equal(chatAppDoorOn({}), true);
  assert.equal(chatAppDoorOn({ SIM_CHAT_APP_DOOR: '1' }), true);
  assert.equal(chatAppDoorOn({ SIM_CHAT_APP_DOOR: '0' }), false);
  assert.equal(CHAT_APP_DOOR, chatAppDoorOn(process.env));
});

test('step 3: no served page names a chat app as a way in unless the door is on', () => {
  assert.deepEqual(promisingPages(servedPages(), CHAT_APP_DOOR), []);
  // the rule itself, both ways, on a page that names one
  const page: [string, string] = ['docs/site/x.md', 'Add the connector in ChatGPT.'];
  assert.deepEqual(promisingPages([page], false), ['docs/site/x.md']);
  assert.deepEqual(promisingPages([page], true), []);
  assert.deepEqual(promisingPages([['docs/site/y.md', 'Paste this line into your agent.']], false), []);
});

test('the New Soul dialog carries the door when it is on, and names no chat app when it is off', () => {
  const html = dialog();
  assert.match(html, /Copy prompt/);
  if (CHAT_APP_DOOR) assert.match(html, /data-chat-app-door="1"[\s\S]*I use a chat app/);
  else assert.doesNotMatch(html, CHAT);
});

test('the door: closed at first; open, Claude by its install link, the world\'s /mcp, three steps and what it cannot do', () => {
  const address = chatAppAddress(WORLD + '/');
  assert.equal(address, `${WORLD}/mcp`);
  const shut = renderToStaticMarkup(<ChatAppDoor worldUrl={WORLD}/>);
  assert.match(shut, /aria-expanded="false"[^>]*>I use a chat app/);
  assert.doesNotMatch(shut, /\/mcp/);
  const link = new URL(claudeInstallLink(address));
  assert.equal(link.origin + link.pathname, 'https://claude.ai/customize/connectors');
  assert.equal(link.searchParams.get('modal'), 'add-custom-connector');
  assert.equal(link.searchParams.get('connectorName'), 'Souls');
  assert.equal(link.searchParams.get('connectorUrl'), address);
  for (const app of ['claude', 'chatgpt', 'other'] as const) {
    const open = renderToStaticMarkup(<ChatAppDoor worldUrl={WORLD} open app={app}/>);
    assert.ok(open.includes(`<code>${WORLD}/mcp</code>`), `${app}: the address to add`);
    assert.match(open, new RegExp(`aria-pressed="true"[^>]*>${{ claude: 'Claude', chatgpt: 'ChatGPT', other: 'Another app' }[app]}<`));
    const steps = new RegExp(`<ol class="bring-agent-chat-steps" data-chat-app="${app}">([\\s\\S]*?)</ol>`).exec(open)?.[1] ?? '';
    assert.equal(steps.match(/<li>/g)?.length, 3, `${app}: three steps`);
    assert.match(steps, /Approve[\s\S]*use Souls/, `${app}: approve on soul.game, then "use Souls" in a new chat`);
    assert.match(open, /Your Soul acts only when you write to it\./);
    assert.doesNotMatch(open, /download|node |soul\.mjs/i, `${app}: no download and no command`);
  }
  const claude = renderToStaticMarkup(<ChatAppDoor worldUrl={WORLD} open/>);
  assert.ok(claude.includes(`href="${claudeInstallLink(address).replace(/&/g, '&amp;')}"`), 'Claude\'s step 1 is the install link');
  assert.match(claude, /Add<\/b>, then <b>Connect[\s\S]*Always allow/);
  const chatgpt = renderToStaticMarkup(<ChatAppDoor worldUrl={WORLD} open app="chatgpt"/>);
  assert.match(chatgpt, /Plugins[\s\S]*Add custom MCP server[\s\S]*Connection[\s\S]*I understand and want to continue[\s\S]*Create as a plugin/);
  assert.ok(chatgpt.includes(`href="${CHATGPT_PLUGINS}"`), 'ChatGPT\'s step 1 opens its Plugins page');
  // #8103: the dialog says which plans each app needs
  assert.match(chatgpt, /Business, Enterprise and Edu[\s\S]*not the phone app/);
  assert.match(claude, /Any Claude plan[\s\S]*Free allows one custom connector[\s\S]*Team or Enterprise an Owner adds it/);
});
