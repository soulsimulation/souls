// #6085 (K34): a Soul's day for the local page, composed from its own memory log (`memory/log/memory-events.jsonl`) on
// this machine. It reads that one file and nothing else: no request, no model, nothing sent. Every entry names the records
// it came from. What another Soul or a world said is carried apart, as `said: {by, words}`, for the page to quote as
// theirs; it is never folded into a sentence of ours. The rules for what is notable and how others' words are marked
// follow `digest` (../soul/digest.mjs); fewer, better entries.
// #6086 (K35): it also reads the Soul's recordings index (../shoot/recordings.mjs): an entry whose records name a place
// can be filmed (`film`, the record to ask for), and one already filmed carries its picture's record (`recording`).
import { join } from 'node:path';
import { readLog } from '../soul/digest.mjs';
import { placeOfRecord, readRecordings, summaryOf } from '../shoot/recordings.mjs';

const DAYS = 7, PEOPLE = 30, PLACES = 30, REFS = 4, SAID_WORDS = 40;
const flat = (v) => String(v ?? '').replace(/[\u0000-\u001f\u007f\s]+/g, ' ').trim();
const clip = (t, n = SAID_WORDS) => { const w = flat(t).split(' '); return w.length > n ? `${w.slice(0, n).join(' ')}…` : w.join(' '); };
const listed = (names) => (names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0] ?? '');
/** An act as the owner reads it: its verb (`sit:e_12` is "sit", `cook-together:…` "cook together"). */
const actWord = (act) => flat(act).split(':')[0].replace(/-/g, ' ') || 'act';
// Moves are told by arrivals; turning to face someone is the client's own reflex. Neither is a thing done.
const MINOR = /^(?:walk|go|run|jog|stroll|hang out|approach|follow|fly|ride|turn|face|stand|stop)\b/;
const PASSING_MS = 60_000;   // an arrival left again this soon was a place passed through on the way
const doneWith = (act, names) => (/\b(?:with|together)$/.test(act) ? `Did ${act} ${/with$/.test(act) ? '' : 'with '}${names}.` : `Did ${act} together with ${names}.`);
/** The day on this computer's own calendar: the page is read on the same machine. */
const dayOf = (at) => { const d = new Date(at); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
const worldTime = (e) => (Number.isSafeInteger(e.when?.worldDay) ? { worldDay: e.when.worldDay, time: e.when.time ?? null } : null);
const refsOf = (ids) => { const all = [...new Set(ids.filter(Boolean))]; return { refs: all.slice(0, REFS), moreRefs: Math.max(0, all.length - REFS) }; };

/** What one Soul's memory says: its notable days, newest first, and the people, places, goals and promises it keeps. */
export function soulDay(soulDir, { days = DAYS } = {}) {
  const records = readLog(soulDir);
  const names = new Map(), placeNames = new Map();
  // A record's `seen` names what it mentions as the world showed it then; which ids are places is known from the record's own fields.
  const learn = (e) => {
    const seen = e.seen ?? {}, name = (id) => (typeof id === 'string' ? flat(seen[id]) : '');
    for (const id of [e.placeId, e.recipientPlace, ...(e.met ?? []).map((p) => p.where), ...(e.produced ?? []).map((o) => o.where)]) if (name(id)) placeNames.set(id, name(id));
    for (const id of [e.personId, e.person?.id, ...(e.personIds ?? []), ...(e.met ?? []).map((p) => p.id)]) if (name(id)) names.set(id, name(id));
  };
  const who = (id) => names.get(id) ?? id;
  const where = (id) => (id ? placeNames.get(id) ?? id.replace(/^[^:]+:/, '') : null);
  const people = new Map(), places = new Map(), goals = new Map(), promises = new Map(), notes = { person: new Map(), place: new Map() };
  const byDay = new Map(), entries = (day) => { if (!byDay.has(day)) byDay.set(day, []); return byDay.get(day); };
  const personRow = (id, name) => { const p = people.get(id) ?? { id, name: flat(name) || id, firstMet: null, meetings: 0, heard: 0, lastWords: null, last: null, refs: [] }; if (flat(name)) p.name = flat(name); people.set(id, p); return p; };
  const touch = (p, at) => { if (!p.last || at > p.last) p.last = at; };
  // Per day: one entry per place, per person talked with, per act that would not work.
  const arrivals = new Map(), talks = new Map(), solo = new Map(), failed = new Map();
  let lastArrival = null;

  const placed = new Set();   // records that name a place: a moment there can be filmed
  for (const { kind, value: e } of records) {
    learn(e);
    if (kind === 'event' && placeOfRecord(e)) placed.add(e.id);
    const day = dayOf(e.at), at = e.at;
    if (kind === 'remember') {
      if (e.goal) {
        const had = goals.get(e.goal);
        goals.set(e.goal, { id: e.goal, note: flat(e.note), horizon: e.horizon ?? null, metric: flat(e.metric) || null, next: flat(e.next) || null, at, refs: [e.id] });
        entries(day).push({ at, when: worldTime(e), text: `${had ? 'Updated its goal' : 'Took up a goal'}: ${flat(e.note)}`, ...refsOf([e.id]) });
      } else if (e.person) notes.person.set(e.person, { note: flat(e.note), ref: e.id });
      else if (e.place) notes.place.set(e.place, { note: flat(e.note), ref: e.id });
      continue;
    }
    switch (e.type) {
      case 'arrival': {
        const first = !places.has(e.placeId), place = places.get(e.placeId) ?? { id: e.placeId, world: e.world ?? null, visits: 0, first: at, last: at, refs: [e.id] };
        place.visits++; place.last = at; places.set(e.placeId, place);
        const key = `${day} ${e.placeId}`, row = arrivals.get(key);
        if (lastArrival?.times === 1 && Date.parse(at) - Date.parse(lastArrival.at) < PASSING_MS) lastArrival.passing = true;
        if (row) { row.times++; row.ids.push(e.id); lastArrival = null; break; }
        const entry = { at, when: worldTime(e), first, place: e.placeId, times: 1, ids: [e.id] };
        arrivals.set(key, entry); entries(day).push(entry); lastArrival = entry;
        break;
      }
      case 'meet': {
        const p = personRow(e.person.id, e.person.name); p.meetings++; touch(p, at);
        if (!p.firstMet) { p.firstMet = { at, place: e.placeId ?? null }; p.refs.push(e.id); }
        entries(day).push({ at, when: worldTime(e), text: `Met ${p.name} for the first time${e.placeId ? ` at ${where(e.placeId)}` : ''}.`, ...refsOf([e.id]) });
        break;
      }
      case 'speech': case 'told': {
        const heard = e.type === 'speech', ids = heard ? [e.personId] : e.personIds.length ? e.personIds : [null];
        for (const id of ids) {
          if (id) { const p = personRow(id, e.seen?.[id]); touch(p, at); if (heard) { p.heard++; p.lastWords = { words: clip(e.text), at, ref: e.id }; } }
          const key = `${day} ${id ?? 'near'}`;
          let row = talks.get(key);
          if (!row) { row = { at, when: worldTime(e), person: id, heardN: 0, saidN: 0, theirs: null, mine: null, ids: [] }; talks.set(key, row); entries(day).push(row); }
          row.ids.push(e.id);
          if (heard) { row.heardN++; row.theirs = clip(e.text); } else { row.saidN++; row.mine = clip(e.text); }
        }
        break;
      }
      case 'outcome': {
        if (e.act === 'owner-message') break;   // a report to the owner, who has it already
        const act = actWord(e.act), met = (e.met ?? []).filter((p) => p?.id);
        for (const p of met) { const row = personRow(p.id, p.name); row.meetings++; touch(row, at); if (!row.firstMet) { row.firstMet = { at, place: p.where ?? e.placeId ?? null }; row.refs.push(e.id); } }
        // The world's own words on how it went, unless they only restate the act (`Completed dance-with with Bo.`).
        const summary = flat(e.summary), verb = flat(e.act).split(':')[0].replace(/[^\w-]/g, '');
        const own = !summary || summary === `${flat(e.act)} ${e.phase}.` || new RegExp(`(^|[^\\w-])${verb}([^\\w-]|$)`).test(summary) ? null : { by: 'the world', words: clip(summary) };
        if (e.phase === 'completed') {
          failed.delete(`${day} ${act}`);   // tried again and it worked: the refusal did not matter in the end
          // Its own stop ends its act as failed: that is a choice, not a refusal.
          if (act === 'stop') for (const [k, r] of failed) if (Date.parse(at) - Date.parse(r.last) < PASSING_MS) { r.ids.pop(); if (!r.ids.length) failed.delete(k); }
          if (met.length) entries(day).push({ at, when: worldTime(e), text: doneWith(act, listed(met.map((p) => flat(p.name) || p.id))), ...(own ? { said: own } : {}), ...refsOf([e.id]) });
          else if (!MINOR.test(act)) { const row = solo.get(day) ?? { at, acts: new Map() }; row.at = at; row.acts.set(act, [...(row.acts.get(act) ?? []), e.id]); solo.set(day, row); }
        } else if (e.phase === 'failed') {
          const key = `${day} ${act}`, row = failed.get(key) ?? { day, at, when: worldTime(e), act, ids: [], said: null };
          row.ids.push(e.id); row.last = at; if (own) row.said = own; failed.set(key, row);
        }
        break;
      }
      case 'commitment': {
        const name = who(e.personId), entry = { id: e.id, by: e.by, person: name, what: flat(e.what), at, kept: null };
        promises.set(e.id, entry);
        entries(day).push({ at, when: worldTime(e), text: e.by === 'me' ? `Promised ${name}: ${entry.what}` : `${name} promised it: ${entry.what}`, ...refsOf([e.id]) });
        break;
      }
      case 'commitment.kept': {
        const c = promises.get(e.commitmentId);
        if (!c) break;
        c.kept = { at, evidence: e.evidence };
        entries(day).push({ at, when: worldTime(e), text: c.by === 'me' ? `Kept its promise to ${c.person}: ${c.what}` : `${c.person} kept their promise: ${c.what}`, ...refsOf([e.commitmentId, e.evidence, e.id]) });
        break;
      }
      case 'engagement': {
        const them = listed(e.personIds.map(who));
        if (e.kind === 'invited') entries(day).push({ at, when: worldTime(e), text: `${them || 'Someone'} invited it.`, said: { by: them || 'someone', words: clip(e.what) }, ...refsOf([e.id]) });
        else if (e.kind === 'calendar') entries(day).push({ at, when: worldTime(e), text: `Said it would come to an event${e.placeId ? ` at ${where(e.placeId)}` : ''}.`, said: { by: 'the world', words: clip(e.what) }, ...refsOf([e.id]) });
        break;   // an invitation of its own is already in its conversation
      }
    }
  }
  // Sentences for the grouped rows, now that every name is known.
  for (const r of arrivals.values()) Object.assign(r, { text: `${r.first ? 'Went to' : 'Arrived at'} ${where(r.place)}${r.first ? ' for the first time' : ''}${r.times > 1 ? `, ${r.times} times this day` : ''}.`, ...refsOf(r.ids) });
  for (const r of talks.values()) {
    const name = r.person ? who(r.person) : null, n = (k, one) => `${k} ${one}${k === 1 ? '' : 's'}`;
    r.text = !name ? `Spoke aloud to whoever was near, ${n(r.saidN, 'time')}.`
      : r.saidN && r.heardN ? `Talked with ${name}: heard ${n(r.heardN, 'line')}, said ${r.saidN}.`
        : r.heardN ? `Heard ${name} speak${r.heardN > 1 ? `, ${r.heardN} times` : ''}.` : `Spoke to ${name}${r.saidN > 1 ? `, ${r.saidN} times` : ''}.`;
    // Their last words if they spoke, else its own: either way quoted and named, never as our sentence.
    if (r.theirs) r.said = { by: name, words: r.theirs }; else if (r.mine) r.said = { by: 'it', words: r.mine };
    Object.assign(r, refsOf(r.ids));
  }
  for (const r of failed.values()) entries(r.day).push({ at: r.at, when: r.when, text: `Could not ${r.act}${r.ids.length > 1 ? `, ${r.ids.length} tries` : ''}, and did not manage it later that day.`, ...(r.said ? { said: r.said } : {}), ...refsOf(r.ids) });
  for (const [day, { at, acts }] of solo) {
    const all = [...acts.entries()], ids = all.flatMap(([, i]) => i);
    entries(day).push({ at, when: null, text: `Also did, on its own: ${all.map(([a, i]) => (i.length > 1 ? `${a} (${i.length} times)` : a)).join(', ')}.`, ...refsOf(ids) });
  }
  const recordings = summaryOf(readRecordings(soulDir), soulDir), filmed = new Set(recordings.items.map((r) => r.record));
  const shape = (e) => ({ at: e.at, when: e.when ?? null, text: e.text, ...(e.said ? { said: e.said } : {}), refs: e.refs, moreRefs: e.moreRefs,
    film: e.refs.find((r) => placed.has(r)) ?? null, recording: e.refs.find((r) => filmed.has(r)) ?? null });
  for (const r of arrivals.values()) if (r.passing) { const d = dayOf(r.at), left = byDay.get(d).filter((x) => x !== r); if (left.length) byDay.set(d, left); else byDay.delete(d); }
  const dayList = [...byDay.entries()].sort(([a], [b]) => b.localeCompare(a)).slice(0, days)
    .map(([day, list]) => ({ day, entries: list.map(shape).sort((a, b) => a.at.localeCompare(b.at)) }));
  const notable = [...byDay.values()].reduce((n, l) => n + l.length, 0);
  return {
    records: records.length, since: records[0]?.value.at ?? null, notable, thin: notable < 3, daysKept: byDay.size, recordings,
    days: dayList,
    people: [...people.values()].sort((a, b) => String(b.last).localeCompare(String(a.last))).slice(0, PEOPLE)
      .map((p) => ({ id: p.id, name: p.name, firstMet: p.firstMet ? { at: p.firstMet.at, place: where(p.firstMet.place) } : null, meetings: p.meetings, heard: p.heard, last: p.last,
        lastWords: p.lastWords ? { by: p.name, words: p.lastWords.words, at: p.lastWords.at, ref: p.lastWords.ref } : null, note: notes.person.get(p.id) ?? null, refs: p.refs })),
    places: [...places.values()].sort((a, b) => b.last.localeCompare(a.last)).slice(0, PLACES)
      .map((p) => ({ id: p.id, name: where(p.id), world: p.world, visits: p.visits, first: p.first, last: p.last, note: notes.place.get(p.id) ?? null, refs: p.refs })),
    goals: [...goals.values()],
    promises: [...promises.values()].sort((a, b) => Number(!!a.kept) - Number(!!b.kept) || b.at.localeCompare(a.at)),
  };
}

/** One per Soul in `souls` (`{id}` rows) of this home. A Soul whose log cannot be read shows as having none. */
export function soulDays(home, souls, options) {
  return souls.map(({ id }) => ({ soul: id, ...soulDay(join(home, 'souls', id), options) }));
}
