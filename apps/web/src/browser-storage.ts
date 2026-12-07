/** The browser's stores, or null where the browser blocks them (#6355): with site storage blocked (Safari with all
 *  cookies blocked, Chrome's "don't allow sites to save data", some embedded views) reading `localStorage` or
 *  `sessionStorage` throws `SecurityError`. A write can still throw (a full store): callers wrap writes in a `try`. */
function store(name: 'localStorage' | 'sessionStorage'): Storage | null {
  try { return globalThis[name] ?? null; } catch { return null; }
}

export function local(): Storage | null { return store('localStorage'); }
export function session(): Storage | null { return store('sessionStorage'); }
