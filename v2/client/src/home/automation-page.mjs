// K29: the dashboard's Automation page, the same view as `automation` (./automation.mjs), read from /api/automation.
const token = location.hash.slice(1);
// Keep the capability out of history and referrers, as the review page does.
history.replaceState(null, '', '/automation');
const node = (tag, text, cls) => { const e = document.createElement(tag); if (text !== undefined) e.textContent = text; if (cls) e.className = cls; return e; };
const when = (v) => { const d = new Date(v); return v && Number.isFinite(d.getTime()) ? d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) : 'not recorded'; };
const list = (parent, title, items, empty) => {
  parent.append(node('h4', title));
  if (!items.length) { parent.append(node('p', empty, 'muted')); return; }
  const ul = node('ul'); for (const t of items) ul.append(node('li', t)); parent.append(ul);
};
async function refresh() {
  const notice = document.querySelector('#notice');
  try {
    const r = await fetch('/api/automation', { headers: { 'x-souls-dashboard': token } });
    if (!r.ok) throw new Error('Could not read this local session. Reopen the dashboard command if needed.');
    const v = await r.json();
    document.querySelector('#state').textContent = v.lines[0];
    document.querySelector('#budget').replaceChildren(node('h2', 'The budget'), node('p', v.lines[1]), node('p', v.lines[2]));
    document.querySelector('#away').replaceChildren(node('h3', 'Away'), node('p', v.lines[3]));
    const souls = document.querySelector('#souls'); souls.replaceChildren();
    for (const s of v.souls) {
      const section = node('section'); section.append(node('h2', s.soul), node('p', `Client ${s.client}`, 'eyebrow'));
      section.append(node('p', `Listening: ${s.listening.how ?? 'none'}${s.listening.answer ? ` (owner said ${s.listening.answer})` : ''}`));
      if (s.listening.warning) section.append(node('p', s.listening.warning, 'warning'));
      list(section, 'Wake rules', s.wakeRules.map((w) => `${w.why ?? JSON.stringify(w.when)} · fired ${w.fired}${w.expiresAt ? ` · until ${when(w.expiresAt)}` : ''}`), 'None.');
      section.append(node('p', `${s.waiting} waiting to be handed.`, 'muted'));
      list(section, 'Scheduled', s.schedule.map((e) => `${e.at ? when(e.at) : e.world ?? e.every ?? e.when ?? e.item ?? ''} · ${e.acts ? e.acts.join(' ') : `wake: ${e.wake}`}`), 'Nothing scheduled.');
      list(section, 'Plan', s.plan ? [JSON.stringify(s.plan)] : [], 'No plan.');
      list(section, 'Reflexes', s.reflexes.map((x) => `${JSON.stringify(x.send)} on ${JSON.stringify(x.when)} · fired ${x.fired} of ${x.max}${x.lastFired ? `, last ${when(x.lastFired)}` : ''} · until ${when(x.expiresAt)}`), 'None.');
      list(section, 'Your messages still open', s.openMessages.map((m) => `since ${when(m.since)}`), 'None.');
      souls.append(section);
    }
    const turns = document.querySelector('#turns'); turns.replaceChildren(node('h3', 'Turns in the last day'));
    if (!v.spent.turns.length) turns.append(node('p', 'No turns recorded.', 'empty'));
    for (const t of v.spent.turns) {
      const row = node('article', undefined, 'event');
      row.append(node('p', `${when(t.at)} · ${t.mode} · ${t.charged ? 'charged' : `free${t.why ? `: ${t.why}` : ''}`}`, 'eyebrow'), node('p', t.cause),
        node('p', `${t.souls.join(', ')}${Number.isFinite(t.tokens?.total) ? ` · ${t.tokens.total} tokens` : ''}`, 'muted'));
      turns.append(row);
    }
    notice.textContent = '';
  } catch (e) { notice.textContent = e.message; }
}
document.querySelector('#refresh').addEventListener('click', refresh);
await refresh();
