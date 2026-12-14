import test from 'node:test';
import assert from 'node:assert/strict';
import { publishSession, type Session } from '../auth-session.ts';
Object.assign(globalThis, { window: globalThis, location: new URL('http://localhost:5960/w/eden/'),
  __simConfig: { v2Stream: '/s/w/x-0/views/a/b/', v2Gateway: '/v2/ws', v2Directory: '/' } });
const { v2Retire } = await import('./owner-mailbox.ts');
const { soulIdOf } = await import('./bridge.ts');
const grant = `soul-${'ab'.repeat(16)}-1`, id = soulIdOf(grant);
const person = (scope: string, getToken: Session['getToken'] = async () => 'synthetic') => ({ mode: 'clerk', ready: true, authed: true, scope, label: 'same display name', getToken, login() {}, logout() {} }) as Session;
const deferred = <T,>() => { let resolve!: (x:T)=>void; const promise=new Promise<T>(r=>{resolve=r;}); return {promise,resolve}; };

test('retirement never crosses an account change while credentials or the authoritative list are pending', async () => {
  const fetchBefore = globalThis.fetch;
  try {
    const token = deferred<string|null>(), tokenStarted=deferred<void>(), requested: string[] = [];
    globalThis.fetch = async url => { requested.push(String(url)); return Response.json({ souls: [{ soul: grant, world: 'eden' }] }); };
    publishSession(person('a', () => { tokenStarted.resolve(); return token.promise; }));
    const pending = v2Retire()!(id);
    await tokenStarted.promise;
    publishSession(person('b')); token.resolve('synthetic-a');
    assert.equal(await pending, false); assert.equal(requested.length, 0);

    const listed=deferred<Response>(), started=deferred<void>();
    globalThis.fetch=async url=>{requested.push(String(url));started.resolve();return listed.promise;};
    publishSession(person('a'));
    const afterList=v2Retire()!(id); await started.promise;
    publishSession(person('b'));
    listed.resolve(Response.json({souls:[{soul:grant,world:'eden'}]}));
    assert.equal(await afterList,false);
    assert.equal(requested.length,1,'no retire request after the account changed');

    const stale=v2Retire()!;
    publishSession({...person('b'),authed:false});
    assert.equal(await stale(id),false,'a stale rendered callback cannot act after sign-out');
    assert.equal(requested.length,1);
  } finally { globalThis.fetch=fetchBefore; }
});

test('a retire the directory answered 200 stands when the same person\'s session is refreshed meanwhile (#8081)', async () => {
  const fetchBefore = globalThis.fetch, dispatchBefore = globalThis.dispatchEvent;
  try {
    const answer = deferred<Response>(), sent = deferred<void>(); let reread = 0;
    globalThis.dispatchEvent = () => { reread++; return true; };
    globalThis.fetch = async url => { if (!String(url).endsWith('/retire')) return Response.json({ souls: [{ soul: grant, world: 'eden' }] }); sent.resolve(); return answer.promise; };
    publishSession(person('a'));
    const pending = v2Retire()!(id); await sent.promise;
    publishSession({ ...person('a'), avatarUrl: 'https://images.invalid/a.png' });
    answer.resolve(Response.json({ ok: true, soul: grant }));
    assert.equal(await pending, true);
    assert.equal(reread, 1, 'the lists are read again, without the retired Soul');
  } finally { globalThis.fetch = fetchBefore; globalThis.dispatchEvent = dispatchBefore; }
});
