import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

// Run the real card module against its HTML ids and the directory's public response shapes.
// No provider, network, browser profile or real account is used.
test('#7750: the pairing card renders and approves chat apps without exposing their redirect', { timeout: 3000 }, async () => {
  const saved = Object.getOwnPropertyDescriptors(globalThis);
  const html = readFileSync(new URL('../pair.html', import.meta.url), 'utf8');
  const chat = { code: 'BCDF-GHJK', device: 'chat: callback.example:8123', label: 'chat app', scope: 'soul', name: 'Wren', soul: null, age: 1, connected: null };
  try {
    for (const mode of ['chat', 'answered', 'creator', 'device']) {
      const listeners = new Set<() => void>();
      const elements = new Map<string, any>();
      for (const match of html.matchAll(/<[^>]+\bid="([^"]+)"[^>]*>/g)) {
        elements.set(match[1], new Proxy({ textContent: '', value: '', hidden: /\bhidden\b/.test(match[0]), disabled: /\bdisabled\b/.test(match[0]) } as any, {
          set(target, key, value) { target[key] = value; for (const notify of listeners) notify(); return true; },
        }));
      }
      const el = (id: string) => { assert.ok(elements.has(id), `the HTML has ${id}`); return elements.get(id); };
      const until = (ready: () => boolean) => new Promise<void>(resolve => {
        const check = () => { if (ready()) { listeners.delete(check); resolve(); } };
        listeners.add(check); check();
      });
      const calls: { path: string; body: any }[] = [];
      const document = { title: '', getElementById: el };
      Object.assign(globalThis, {
        window: new EventTarget(), document, location: new URL('http://127.0.0.1/pair?code=BCDF-GHJK'),
        fetch: async (path: string, init?: RequestInit) => {
          if (path === '/v1/auth/config') return Response.json({}, { status: 404 });
          if (path === '/w/hamlet/v1/config') return Response.json({ worldName: 'Hamlet' });
          const body = JSON.parse(String(init?.body)); calls.push({ path, body });
          assert.equal(body.test_person, 'fixture-owner');
          assert.equal(init?.method, 'POST');
          if (path === '/v1/pair/show') return mode === 'answered'
            ? Response.json({ answered: { ...chat, state: 'approved', connected: true, at: 1_800_000_000 } }, { status: 410 })
            : Response.json(mode === 'chat' ? chat : { ...chat, label: 'Claude Code', device: 'studio laptop', name: null,
              ...(mode === 'creator' ? { scope: 'creator', world: 'hamlet' } : {}) });
          assert.equal(path, '/v1/pair/approve'); assert.equal(body.code, chat.code); assert.equal(body.confirm, true);
          return Response.json({ ok: true });
        },
      });
      await import(`../src/pairing/card.ts?chat-app-fixture=${mode}`);
      // Settle the automatic signed-out look before the explicit local test sign-in.
      await new Promise<void>(resolve => setImmediate(resolve));
      el('person').value = 'fixture-owner';
      el('who').onsubmit({ preventDefault() {} });
      if (mode === 'answered') {
        await until(() => el('said').textContent.startsWith('Already approved:'));
        assert.equal(document.title, 'Approve a chat app');
        assert.match(el('said').textContent, /chat app is connected as Wren/);
        assert.doesNotMatch(el('said').textContent, /callback|8123/);
        assert.equal(el('card').hidden, true);
      } else {
        await until(() => !el('card').hidden);
        assert.equal(el('approve').disabled, false);
        assert.equal(el('age').textContent, '1 second ago');
        if (mode === 'chat') {
          assert.equal(document.title, 'Approve a chat app');
          assert.equal(el('heading').textContent, 'A chat app is asking to act as your Soul');
          assert.equal(el('approve').textContent, 'Approve this chat app');
          assert.equal(el('device-label').hidden, true); assert.equal(el('device').hidden, true);
          assert.equal(el('device').textContent, '');
          await el('approve').onclick();
          assert.equal(el('said').textContent, 'Approved. The chat app can now act as your Soul.');
          assert.deepEqual(calls.map(c => c.path), ['/v1/pair/show', '/v1/pair/approve']);
        } else {
          assert.equal(el('approve').textContent, 'Approve this device');
          assert.equal(el('device').hidden, false); assert.equal(el('device').textContent, 'studio laptop');
          assert.equal(el('heading').textContent, mode === 'creator' ? 'An agent is asking for godmode in Hamlet' : 'A device is asking to act as your Soul');
        }
      }
    }
  } finally {
    for (const key of ['window', 'document', 'location', 'fetch']) {
      if (saved[key]) Object.defineProperty(globalThis, key, saved[key]);
      else Reflect.deleteProperty(globalThis, key);
    }
  }
});
