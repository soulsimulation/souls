// #6085 (K34): a Soul's day on the local page: its notable days, the people and places it knows, its goals and promises.
// Words another Soul or a world said arrive apart (`said`) and are shown as a quotation with whose words they are.
const clock = (v) => { const d = new Date(v); return Number.isFinite(d.getTime()) ? d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' }) : ''; };
const date = (v) => { const d = new Date(v); return Number.isFinite(d.getTime()) ? d.toLocaleDateString(undefined, { dateStyle: 'medium' }) : 'date not recorded'; };
const dayName = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' }); };

export function dayView(section, day, node) {
  section.append(node('h3', 'Its day'));
  if (!day || !day.records) { section.append(node('p', 'Nothing in its memory on this computer yet: no day to show.', 'empty')); return; }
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
      said(li, e.said); record(li, e.refs, e.moreRefs); list.append(li);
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
