import { mapView } from './map-app.mjs';
import { awayModeLine, inboxSummary, pendingNote, reasonWords, settingsLine, tokensLine } from './inbox-review.mjs';
import { dayView } from './soul-day-app.mjs';
const token = location.hash.slice(1);
// Keep the capability out of history/referrers; it is never read from world or log text.
history.replaceState(null, '', '/');
const node = (tag, text, cls) => { const e = document.createElement(tag); if (text !== undefined) e.textContent = text; if (cls) e.className = cls; return e; };
const time = (v) => { if (v === null || v === undefined) return 'Time not recorded'; const d = new Date(v); return Number.isFinite(d.getTime()) ? d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }) : 'Time not recorded'; };
const key = (soul, id) => `intention-${encodeURIComponent(soul)}-${encodeURIComponent(id)}`;
async function api(path, body) {
  const r = await fetch(path, { method: body ? 'POST' : 'GET', headers: { 'x-souls-dashboard': token, ...(body ? { 'content-type': 'application/json' } : {}) }, ...(body ? { body: JSON.stringify(body) } : {}) });
  if (!r.ok) throw new Error('Could not read this local session. Reopen the dashboard command if needed.');
  return r.json();
}
// #6086: a kept recording, as a blob the page shows (its CSP allows blob: pictures only).
const picture = async (path) => { const r = await fetch(path, { headers: { 'x-souls-dashboard': token } }); return r.ok ? URL.createObjectURL(await r.blob()) : null; };
function outcome(parent, rows) {
  if (!rows?.some((r) => r.action || r.receipt)) { parent.append(node('p', 'No act result recorded for this wake.', 'muted')); return; }
  for (const r of rows.filter((r) => r.action || r.receipt)) parent.append(node('p', `${r.action?.verbs.join(', ') || 'Act'} · receipt ${r.receipt?.sequence ?? r.action?.sequence ?? 'not recorded'} · ${r.receipt?.phase ?? 'sent; final result not recorded'}${r.receipt?.code ? ` · ${r.receipt.code}` : ''}`, 'evidence'));
}
// #6084 (K33): where the Soul is and what it is doing, its client, what runs by itself, and its journal.
const CURRENT = { current: 'current', behind: 'a newer client is served: ask your agent to upgrade', restart: 'running an older client than the one installed: it changes at its next restart', source: 'run from a source checkout', unknown: 'version not reported' };
function basicsOf(section, b, meta, after) {
  if (!b) { section.append(node('p', 'Nothing more is recorded for this Soul on this computer.', 'muted')); after?.(); return; }
  const c = b.client, w = b.where, d = b.doing, a = b.automation;
  mapView(section, b.soul, api, node); // #6110: its overhead map, from its own client's copy
  section.append(node('h3', 'Now'));
  if (!c.running) section.append(node('p', 'Its client is not running on this computer: what follows is what is on disk, as last saved.', 'warning'));
  section.append(node('p', w ? `At ${w.placeName ?? w.place ?? 'an unnamed place'} in ${w.world ?? meta?.world ?? 'its world'}${w.posture ? ` · ${w.posture}` : ''}${w.seenAt ? ` · seen ${time(w.seenAt)}` : ''}${w.worldDay !== null && w.time ? ` (world day ${w.worldDay}, ${w.time})` : ''}` : 'Where it is: not recorded on this computer yet.'));
  if (d.status) section.append(node('p', `Its status line: ${d.status}`));
  if (d.inWorld === false && d.say) section.append(node('p', d.say, 'warning'));
  section.append(node('p', `Last act sent: ${d.lastActAt ? time(d.lastActAt) : 'none recorded'}${d.unanswered ? ` · ${d.unanswered} waiting for the world's answer` : ''}${d.lastCommand ? ` · last asked of its client: ${d.lastCommand.op}, ${time(d.lastCommand.at)}` : ''}`, 'muted'));
  if (c.running) section.append(node('p', `Client: ${c.connected ? 'connected to its world' : 'running, not connected to its world'} · ${c.version ? `${c.version}, ` : ''}${CURRENT[c.current] ?? c.current}${c.latest && c.current === 'behind' ? ` (${c.latest})` : ''}.`, c.running && c.connected && c.current === 'current' ? '' : 'warning'));
  after?.();   // #6085: its day, between where it is now and what runs by itself
  section.append(node('h3', 'What runs by itself'));
  if (!a.saved) section.append(node('p', 'No saved client state: no wake rules or reflexes recorded.', 'muted'));
  const budget = a.budget ? `${a.budget.hour ?? 'default'} an hour${a.budget.day !== null ? `, at most ${a.budget.day} a day` : ''}` : 'not set';
  section.append(node('p', `Wake rules: ${a.wakes.length} · budget ${budget} · ${a.deliveredLastDay} delivered in the last 24 hours${a.queued ? ` · ${a.queued} waiting` : ''}`));
  for (const r of a.wakes) section.append(node('p', `${r.id} · ${r.why}${r.called ? ' · when its name is said' : ''} · fired ${r.fired}${r.expiresAt ? ` · until ${time(r.expiresAt)}` : ''}`, 'rule'));
  section.append(node('p', `Schedule: ${a.schedule.length ? `${a.schedule.length} entries` : 'nothing scheduled'}${a.scheduleUnread ? ` · ${a.scheduleUnread} lines could not be read` : ''}`));
  for (const e of a.schedule) section.append(node('p', `${e.line} · ${e.status}`, 'rule'));
  section.append(node('p', `Reflexes: ${a.reflexes.length || 'none'}`));
  for (const r of a.reflexes) section.append(node('p', `${r.id} · when ${r.when} · send ${r.send ?? '?'} · fired ${r.fired}`, 'rule'));
  section.append(node('h3', 'Journal'));
  if (!b.journal.lines.length) section.append(node('p', 'No journal on this computer yet.', 'empty'));
  else {
    section.append(node('p', `Newest first, from ${b.journal.days} day${b.journal.days === 1 ? '' : 's'} kept. Words from worlds and other Souls are theirs, shown as written.`, 'muted'));
    const list = node('ol', undefined, 'journal');
    for (const l of b.journal.lines) { const li = node('li'); li.append(node('span', l.day, 'day'), document.createTextNode(` ${l.line}`)); list.append(li); }
    section.append(list);
  }
  section.append(node('h3', 'While you were away'));
}
async function refresh() {
  const notice = document.querySelector('#notice');
  try {
    const data = await api('/api/review'), review = data.away;
    const line = awayModeLine(review), mode = document.querySelector('#mode');
    mode.textContent = line.text + tokensLine(review.tokens) + settingsLine(review.settings); mode.title = line.code ?? '';
    const warnings = [];
    if (review.dropped) warnings.push(`${review.dropped} older log rows are no longer retained.`);
    if (review.invalid) warnings.push(`${review.invalid} incomplete or invalid log rows could not be read.`);
    if (review.unreadable) warnings.push('The log could not be read.');
    if (review.mode === 'unknown') warnings.push('Away mode could not be read; its state is unknown.');
    notice.textContent = warnings.join(' ');
    const root = document.querySelector('#review'), nav = document.querySelector('#souls-nav'); root.replaceChildren(); nav.replaceChildren();
    const ids = [...new Set([...data.souls.map((s) => s.id), ...review.events.map((e) => e.soul)])];
    if (!ids.length) root.append(node('p', 'No Souls live in this home yet.', 'empty'));
    for (const id of ids) {
      const meta = data.souls.find((s) => s.id === id), snapshot = review.souls.find((s) => s.soul === id), events = review.events.filter((e) => e.soul === id);
      const section = node('section'); section.id = `soul-${encodeURIComponent(id)}`;
      const link = node('a', meta?.name ?? id); link.href = `#${section.id}`; nav.append(link);
      section.append(node('h2', meta?.name ?? id), node('p', meta?.world ?? 'Local Soul', 'eyebrow'));
      basicsOf(section, (data.basics ?? []).find((b) => b.soul === id), meta, () => dayView(section, (data.days ?? []).find((d) => d.soul === id), node, { soul: id, api, picture, browser: data.browser, again: refresh }));
      if (!snapshot?.available) section.append(node('p', 'Client unavailable. Current intentions and cancellations cannot be verified; this history may be incomplete.', 'warning'));
      else {
        const state = node('p', snapshot.ownerPresent ? 'Owner chat is present.' : snapshot.restingReason ? `Resting: ${reasonWords(snapshot.restingReason)}.` : snapshot.connected ? 'Client connected.' : 'Client disconnected.');
        if (snapshot.restingReason) state.title = snapshot.restingReason;
        section.append(state);
        // #5864: the owner's own agent, rung when a word is kept while this computer is away.
        const bell = node('p', snapshot.bell ? `Bell: ${snapshot.bell.url} · ${snapshot.bell.say}` : 'Bell: off. Run away bell <https url> --soul <id> to notify your own agent.', snapshot.bell?.reason ? 'warning' : 'muted');
        if (snapshot.bell?.reason) bell.title = snapshot.bell.reason;
        section.append(bell);
        if (snapshot.pending.length) {
          section.append(node('h3', 'Waiting for review'));
          for (const p of snapshot.pending) {
            const wake = node('p', `${time(p.happenedAt)} · ${p.reason ?? 'Reason not recorded'}${pendingNote(p, snapshot.restingReason)}${p.missed ? ' · missed while offline' : ''}`);
            if (!p.eligible && snapshot.restingReason) wake.title = snapshot.restingReason;
            section.append(wake);
          }
        }
      }
      section.append(node('h3', 'Kept inbox'));
      for (const row of inboxSummary(snapshot?.inbox, time)) section.append(node('p', row.text, row.style));
      section.append(node('h3', 'Intentions'));
      if (snapshot?.discardedOutcomes || snapshot?.discardedCancellations) section.append(node('p', `${snapshot.discardedOutcomes} older outcomes and ${snapshot.discardedCancellations} older cancellations no longer retained.`, 'warning'));
      const intentions = new Map((snapshot?.intentions ?? []).map((i) => [i.intentionId, i]));
      // Old history is navigable, but is never sufficient authority to enable cancellation.
      for (const c of [...(snapshot?.cancelled ?? []), ...(snapshot?.outcomes ?? [])].filter((r) => r.intentionId)) if (!intentions.has(c.intentionId)) intentions.set(c.intentionId, { ...c, historical: true });
      for (const e of events) if (e.intentionId && !intentions.has(e.intentionId)) intentions.set(e.intentionId, { intentionId: e.intentionId, reason: e.reason, historical: true });
      if (!intentions.size) section.append(node('p', snapshot?.available ? 'No current intentions reported.' : 'Current intentions unknown.', 'muted'));
      for (const i of intentions.values()) {
        const card = node('div', undefined, 'intention'); card.id = key(id, i.intentionId);
        card.append(node('strong', i.reason ?? i.intentionId), node('p', `${i.intentionId}${i.kind ? ` · ${i.kind}` : ''}${i.status ? ` · ${i.status}` : ''}`, 'muted'));
        const cancelled = snapshot?.cancelled?.find((c) => c.intentionId === i.intentionId);
        if (cancelled) card.append(node('p', `Cancelled · ${time(cancelled.happenedAt)}`));
        else if (i.historical) card.append(node('p', 'History only; current status is not reported.', 'muted'));
        else {
          const button = node('button', 'Cancel intention'); button.type = 'button';
          button.addEventListener('click', async () => {
            button.disabled = true;
            try {
              const result = await api('/api/cancel', { soul: id, intentionId: i.intentionId });
              if (!result.ok) throw new Error(result.detail ?? result.code ?? 'Cancellation was not confirmed.');
              await refresh(); document.querySelector('#notice').textContent = 'Intention cancelled. Future work is prevented. An already sent act is unchanged.';
            } catch (e) { notice.textContent = e.message; button.disabled = false; }
          }); card.append(button);
        }
        section.append(card);
      }
      if (snapshot?.outcomes?.length) {
        section.append(node('h3', 'Confirmed turn records'));
        for (const r of [...snapshot.outcomes].reverse()) {
          const record = node('article', undefined, 'event');
          record.append(node('p', `${r.event ?? 'recorded'} · ${time(r.happenedAt)}`, 'eyebrow'), node('p', r.outcome ?? 'No review outcome recorded.'), node('p', `Wake: ${r.wakeId ?? 'not recorded'} · Turn: ${r.turnId ?? 'not recorded'}`, 'muted'));
          if (r.intentionId) { const a = node('a', `Intention: ${r.intentionId}`); a.href = `#${key(id, r.intentionId)}`; record.append(a); }
          outcome(record, [r]); section.append(record);
        }
      }
      section.append(node('h3', 'Wake history'));
      if (!events.length) section.append(node('p', 'No retained wake history. This does not prove that no work happened.', 'empty'));
      for (const e of [...events].reverse()) {
        const card = node('article', undefined, `event ${e.event}`);
        card.append(node('p', `${e.event.toUpperCase()} · ${time(e.at)}`, 'eyebrow'), node('h4', e.reason ?? 'Reason not recorded'));
        card.append(node('p', `Wake originally ${time(e.happenedAt)} · ${e.wakeId}`, 'muted'));
        if (e.intentionId) { const a = node('a', `Intention: ${e.intentionId}`); a.href = `#${key(id, e.intentionId)}`; card.append(a); }
        card.append(node('p', `Turn: ${e.turnId ?? 'not started / not recorded'}`, 'muted'), node('p', e.outcome ?? (e.event === 'started' ? 'Turn started; its result is not recorded here.' : e.event === 'queued' ? 'Waiting; no completion recorded.' : 'No outcome recorded.')));
        const recorded = (snapshot?.outcomes ?? []).filter((r) => r.wakeId === e.wakeId && r.turnId === e.turnId);
        outcome(card, recorded.length ? recorded : [e]);
        section.append(card);
      }
      root.append(section);
    }
  } catch (e) { notice.textContent = e.message; }
}
document.querySelector('#refresh').addEventListener('click', refresh);
await refresh();
