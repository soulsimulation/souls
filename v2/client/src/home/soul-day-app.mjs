// #6085 (K34): a Soul's day on the local page: its notable days, the people and places it knows, its goals and promises.
// Words another Soul or a world said arrive apart (`said`) and are shown as a quotation with whose words they are.
const clock = (v) => { const d = new Date(v); return Number.isFinite(d.getTime()) ? d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' }) : ''; };
const date = (v) => { const d = new Date(v); return Number.isFinite(d.getTime()) ? d.toLocaleDateString(undefined, { dateStyle: 'medium' }) : 'date not recorded'; };
const dayName = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' }); };

// #6086 (K35): recordings in retrospect. Off until the owner's click; with no browser on this computer, it says so and
// offers nothing to film. A picture is shown at the moment it is of; a moment with a place can be filmed on a click.
const MB = (n) => `${(n / 1024 / 1024).toFixed(n < 10 * 1024 * 1024 ? 1 : 0)} MB`;
export function recordingsLine(r, browser) {
  if (!r) return { text: 'Recordings: not available for this Soul.', can: null };
  if (r.unreadable) return { text: 'Recordings: its index could not be read, so nothing is made or removed.', can: null };
  if (!r.on) return { text: `Recordings are off. When on, a picture of a remembered moment is made only when you ask for it, afterwards, from the world's public history as any visitor would see it; kept up to ${MB(r.limitBytes)} on this computer, oldest removed first.`, can: 'on' };
  if (!browser) return { text: 'Recordings are on, but this computer has no headless browser, so no recording can be made here.', can: 'off', warn: true };
  const last = r.lastRefusal ? ` The last request made nothing (${r.lastRefusal.code}).` : '';
  return { text: `Recordings are on: ${r.items.length} kept, ${MB(r.usedBytes)} of ${MB(r.limitBytes)}; the oldest go first.${last}`, can: 'off' };
}

export function dayView(section, day, node, { soul = null, api = null, picture = null, browser = false, again = null } = {}) {
  section.append(node('h3', 'Its day'));
  if (!day || !day.records) { section.append(node('p', 'Nothing in its memory on this computer yet: no day to show.', 'empty')); return; }
  const rec = day.recordings, line = recordingsLine(rec, browser), canFilm = !!(api && rec?.on && browser && !rec.unreadable);
  const status = node('p', line.text, line.warn ? 'warning' : 'muted');
  if (api && line.can) {
    const b = node('button', line.can === 'on' ? 'Turn recordings on' : 'Turn recordings off');
    b.addEventListener('click', async () => { b.disabled = true; try { await api('/api/recordings', { soul, on: line.can === 'on' }); await again?.(); } catch (e) { status.textContent = e.message; b.disabled = false; } });
    status.append(document.createTextNode(' '), b);
  }
  section.append(status);
  const recording = (li, e) => {
    if (e.recording && picture) {
      const img = node('img', undefined, 'recording'); img.alt = `A picture of this moment, made afterwards from the world's history`;
      void picture(`/api/recording?soul=${encodeURIComponent(soul)}&record=${encodeURIComponent(e.recording)}`).then((url) => { if (url) img.src = url; else img.remove(); });
      li.append(img);
    } else if (e.film && canFilm) {
      const b = node('button', 'Film this moment'), note = node('span', '', 'muted');
      b.addEventListener('click', async () => {
        b.disabled = true; note.textContent = ' Filming from the world\'s history…';
        try { const r = await api('/api/film', { soul, record: e.film }); if (r.ok) await again?.(); else { note.textContent = ` ${r.detail ?? r.code}`; b.disabled = false; } } catch (err) { note.textContent = ` ${err.message}`; b.disabled = false; }
      });
      li.append(b, note);
    }
  };
  const said = (parent, s) => {
    if (!s) return;
    const q = node('blockquote', undefined, 'said');
    q.append(node('span', s.by === 'it' ? 'It said:' : s.by === 'the world' ? 'The world said:' : `${s.by} said:`, 'who'), node('q', s.words));
    parent.append(q);
  };
  const record = (parent, refs, more = 0) => { if (refs?.length) parent.append(node('p', `record${refs.length + more > 1 ? 's' : ''} ${refs.join(', ')}${more ? ` and ${more} more` : ''}`, 'record')); };
  if (day.thin) section.append(node('p', `Little is recorded yet: ${day.records} memory record${day.records === 1 ? '' : 's'} since ${date(day.since)}. All of it is shown; nothing is added.`, 'warning'));
  else section.append(node('p', `Newest day first, from its memory log. Each line names the records it came from. Quoted words are what others said, in their words; they are not facts.`, 'muted'));
  day.days.forEach((d, i) => {
    const box = node('details', undefined, 'day'); box.open = i === 0;
    box.append(node('summary', `${dayName(d.day)} · ${d.entries.length} notable`));
    const list = node('ol', undefined, 'timeline');
    for (const e of d.entries) {
      const li = node('li');
      li.append(node('span', `${clock(e.at)}${e.when ? ` · world day ${e.when.worldDay}${e.when.time ? `, ${e.when.time}` : ''}` : ''}`, 'at'), node('p', e.text));
      said(li, e.said); recording(li, e); record(li, e.refs, e.moreRefs); list.append(li);
    }
    box.append(list); section.append(box);
  });
  if (day.daysKept > day.days.length) section.append(node('p', `${day.daysKept - day.days.length} earlier days are in its memory log; \`memory <words>\` searches them.`, 'muted'));

  section.append(node('h3', 'People it knows'));
  if (!day.people.length) section.append(node('p', 'No one yet.', 'empty'));
  for (const p of day.people) {
    const card = node('div', undefined, 'known');
    card.append(node('strong', p.name), node('p', [p.firstMet ? `First met ${date(p.firstMet.at)}${p.firstMet.place ? ` at ${p.firstMet.place}` : ''}` : 'Heard, not met in person', `met ${p.meetings} time${p.meetings === 1 ? '' : 's'}`, `heard ${p.heard}`, p.last ? `last ${date(p.last)}` : null].filter(Boolean).join(' · '), 'muted'));
    said(card, p.lastWords);
    if (p.note) card.append(node('p', `Its own note: ${p.note.note}`));
    record(card, [...p.refs, p.lastWords?.ref, p.note?.ref].filter(Boolean));
    section.append(card);
  }

  section.append(node('h3', 'Places it has been'));
  if (!day.places.length) section.append(node('p', 'None recorded yet.', 'empty'));
  for (const p of day.places) {
    const card = node('div', undefined, 'known');
    card.append(node('strong', p.name), node('p', `${p.world ? `${p.world} · ` : ''}${p.visits} visit${p.visits === 1 ? '' : 's'} · first ${date(p.first)} · last ${date(p.last)}`, 'muted'));
    if (p.note) card.append(node('p', `Its own note: ${p.note.note}`));
    record(card, [...p.refs, p.note?.ref].filter(Boolean));
    section.append(card);
  }

  section.append(node('h3', 'Goals and promises'));
  if (!day.goals.length && !day.promises.length) section.append(node('p', 'No goals or promises recorded.', 'empty'));
  for (const g of day.goals) {
    const card = node('div', undefined, 'known');
    card.append(node('strong', g.note), node('p', [g.horizon && `for ${g.horizon === 'today' ? 'today' : `this ${g.horizon}`}`, g.metric && `measured by ${g.metric}`, g.next && `next: ${g.next}`, `set ${date(g.at)}`].filter(Boolean).join(' · '), 'muted'));
    record(card, g.refs); section.append(card);
  }
  for (const c of day.promises) {
    const card = node('div', undefined, `known promise ${c.kept ? 'kept' : 'open'}`);
    card.append(node('strong', c.by === 'me' ? `To ${c.person}: ${c.what}` : `From ${c.person}: ${c.what}`), node('p', `${c.kept ? `kept ${date(c.kept.at)}` : 'open'} · made ${date(c.at)}`, 'muted'));
    record(card, [c.id, c.kept?.evidence].filter(Boolean)); section.append(card);
  }
}
