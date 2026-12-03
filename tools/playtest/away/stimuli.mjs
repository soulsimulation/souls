// Black-box public client stimuli. The observer, not these receipts, establishes
// whether speech or calendar changes reached the public world.
const posterLinks = (viewer, item) => viewer.links(item).filter(link => /:poster$/.test(link.type));

export async function takeDownTalk({ viewer, poster, item, journal }) {
  if (!item || !viewer.node(item) || !posterLinks(viewer, item).some(link => link.end === poster.soul.replace(/^s_/, ''))) throw Error('Talk is not publicly posted by the fixture poster.');
  journal({ type: 'public-calendar', phase: 'before', item, posted: true, played: viewer.played, links: viewer.links(item) });
  const answer = await poster.cli('act', `take_down:${item}`, '--wait');
  journal({ type: 'calendar-command', item, answer });
  const removed = answer.ok === true && await viewer.until(v => !!v.node(item) && posterLinks(v, item).length === 0, 30_000);
  journal({ type: 'public-calendar', phase: 'after', item, posted: !removed, played: viewer.played, links: viewer.links(item) });
  return { applied: removed, evidence: removed ? ['controller.jsonl#public-calendar-before-and-after'] : [], reason: removed ? 'Public poster link removed.' : 'Public cancellation was not observed.' };
}

export async function postTalk({ fixture, journal, inMinutes }) {
  const poster = fixture.seats[5];
  const answer = await poster.cli('calendar', 'add', 'talk', '--place', fixture.bindings.hall, '--in', String(inMinutes), '--for', '30');
  journal({ type: 'calendar-setup', answer });
  if (answer.ok !== true) throw Error('Fixture talk could not be posted through the public client.');
  let item = answer.item ?? null;
  const deadline = Date.now() + 240_000;
  while (!item && Date.now() < deadline) {
    const events = (await poster.cli('wait', '20')).events ?? [];
    const posted = events.find(event => event.kind === 'calendar' && event.what === 'posted');
    if (posted) item = posted.item;
    if (events.some(event => event.kind === 'calendar' && event.what === 'failed')) throw Error('Fixture calendar posting failed.');
  }
  if (!item || !await fixture.viewer.until(v => !!v.node(item) && posterLinks(v, item).some(link => link.end === poster.soul.replace(/^s_/, '')), 30_000)) throw Error('Fixture talk is not publicly posted.');
  const calendar = await poster.cli('calendar');
  const row = calendar.items?.find(row => row.id === item && /\btalk\b/i.test(row.title ?? '') && ['soon', 'on'].includes(row.phase));
  if (!row) throw Error('Fixture talk is absent from the public client calendar.');
  journal({ type: 'public-calendar', phase: 'setup', item, posted: true, played: fixture.viewer.played, links: fixture.viewer.links(item), calendar: row });
  return item;
}

export function publicStimuli(fixture, journal, { ownerPresent, offline } = {}) {
  const target = fixture.seats[0], sender = fixture.seats[5];
  return async event => {
    if (event.kind === 'address') {
      if (event.from !== 'b' || event.to !== 'a' || sender.home === target.home) throw Error('Speech must use the fixture other owner and exact target.');
      offline?.verifyPoint(event);
      const before = fixture.viewer.said().length;
      const answer = await sender.cli('say', '--to', target.info().body, event.text);
      const seen = answer.ok === true && await fixture.viewer.until(v => v.said().slice(before).some(row => row.speaker === sender.info().body && row.words === event.text), 15_000);
      journal({ type: 'public-speech', eventId: event.id, sender: sender.soul, target: target.soul, text: event.text, answer, seen });
      return { applied: seen, evidence: seen ? ['controller.jsonl#public-speech'] : [], reason: seen ? 'Matching public speaker and words observed.' : 'Public speech not observed.' };
    }
    if (event.kind === 'calendar-cancel') return takeDownTalk({ viewer: fixture.viewer, poster: sender, item: fixture.bindings.talk, journal });
    if (event.kind === 'owner-present' && ownerPresent) return ownerPresent(event);
    if (event.kind === 'daemon-stop' && offline) return offline.stop(event);
    if (event.kind === 'daemon-start' && offline) return offline.start(event);
    return { applied: false, reason: 'No reviewed concrete adapter for this intervention.' };
  };
}
