// The test-only stand-in for clerk-js that the god-skill browser tests put on the page (ctx.addInitScript) before the app
// loads, so the real ClerkProvider/useAuth run unchanged. One copy, so the tests cannot go stale apart (#6973).
// The signed-in subject is localStorage `stubClerk.user`; its session tokens come from `window.__stubClerkMint(sub)`,
// which each test exposes with its own synthetic issuer. A signed-in subject also sets Clerk's __client_uat hint. Block the Clerk host (`ctx.route(/clerk\.example\.test/, abort)`).
//   loadMs  how long load() takes before Clerk reports ready (the page first renders as nobody, as with the real one)
//   name    'sub' (first name and address from the subject) or a fixed first name (address gene@example.test)
//   modal   openSignIn/redirectToSignIn show a small dialog whose [data-stub-clerk-continue] signs in as user_gene
export function clerkStandIn({ loadMs = 600, name = 'sub', modal = false } = {}) {
  return `(() => {
  const KEY = 'stubClerk.user', listeners = new Set(), NAME = ${JSON.stringify(name)};
  const make = () => { const sub = window.Clerk && window.Clerk.loaded ? localStorage.getItem(KEY) : null;
    if (!sub) return { client: { sessions: [], signedInSessions: [], activeSessions: [], lastActiveSessionId: null }, session: null, user: null, organization: null };
    const user = NAME === 'sub' ? { id: sub, firstName: sub.slice(5), primaryEmailAddress: { emailAddress: sub + '@example.test' }, emailAddresses: [], organizationMemberships: [] }
      : { id: sub, firstName: NAME, primaryEmailAddress: { emailAddress: 'gene@example.test' }, emailAddresses: [], organizationMemberships: [] };
    const sid = 'sess_' + sub.replace(/[^A-Za-z0-9]/g, '');
    const session = { id: sid, status: 'active', user, actor: null, lastActiveToken: { jwt: { claims: { sub, sid, iss: 'https://clerk.example.test' } } }, factorVerificationAge: null,
      getToken: async () => window.__stubClerkMint(sub), checkAuthorization: () => true };
    return { client: { sessions: [session], signedInSessions: [session], activeSessions: [session], lastActiveSessionId: sid }, session, user, organization: null }; };
  // Clerk's own signed-in hint: the page loads Clerk at once only when __client_uat is non-zero (auth-ui.ts clerkSignedInHint).
  const hint = (on) => { try { document.cookie = '__client_uat=' + (on ? Math.floor(Date.now() / 1000) : 0) + '; path=/'; } catch { /* no cookies */ } };
  if (localStorage.getItem(KEY)) hint(true);
  let state = make();
  const emit = () => { state = make(); for (const l of listeners) l({ ...state }); };
  const dialog = () => { if (!${modal} || document.querySelector('[data-stub-clerk]')) return; const d = document.createElement('div'); d.dataset.stubClerk = '1';
    d.style.cssText = 'position:fixed;inset:0;z-index:2147483647;background:rgba(0,0,0,.4);display:grid;place-items:center';
    d.innerHTML = '<div style="background:#fff;color:#111;padding:24px;border-radius:12px;font:15px system-ui"><p>Sign in (test Clerk)</p><button data-stub-clerk-continue style="font:15px system-ui;padding:8px 14px">Continue as gene</button></div>';
    d.querySelector('button').onclick = () => { localStorage.setItem(KEY, 'user_gene'); hint(true); d.remove(); emit(); }; document.body.append(d); };
  window.Clerk = { loaded: false, status: 'loading', version: 'stub', sdkMetadata: {}, instanceType: 'production', frontendApi: 'clerk.example.test', isSatellite: false,
    get client() { return state.client; }, get session() { return state.session; }, get user() { return state.user; }, get organization() { return null; },
    // Clerk Core 3 (#4888): useAuth reads the last emitted resources once loaded, and stays "not loaded" without them.
    get __internal_lastEmittedResources() { return this.loaded ? state : undefined; },
    async load() { await new Promise((r) => setTimeout(r, ${Number(loadMs)})); this.loaded = true; this.status = 'ready'; emit(); },
    addListener(l, o) { listeners.add(l); if (!o?.skipInitialEmit) l({ ...state }); return () => listeners.delete(l); },
    on(event, handler) { if (event === 'status' && typeof handler === 'function') setTimeout(() => handler(this.status), 0); }, off() {}, __internal_getOption() {}, __internal_updateProps() {}, telemetry: { record() {} },
    openSignIn() { dialog(); }, openSignUp() { dialog(); }, closeSignIn() {}, async signOut() { localStorage.removeItem(KEY); hint(false); emit(); },
    async setActive() {}, buildSignInUrl() { return location.href; }, buildSignUpUrl() { return location.href; }, redirectToSignIn() { dialog(); } };
  // Clerk Core 3 loads its UI as a second script and waits for this constructor; the stand-in draws no Clerk UI.
  window.__internal_ClerkUICtor = class StubClerkUI {};
})();`;
}
