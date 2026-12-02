// Joined-build case: participants issue one command each; observations never
// become commands. World setup belongs to the creator before the measured run.
export async function joinBuild(seats, activity) {
  const receipts = [];
  for (const seat of seats) {
    const answer = await seat.command('join', activity);
    if (!answer?.ok) throw new Error(`join refused: ${answer?.code ?? answer?.refused ?? 'no-receipt'}`);
    receipts.push({ok: true});
  }
  return receipts;
}

export function judgeBuild({places, filled, unsupported = [], stuck = [], landedOn = [], closeness = []}) {
  const present = new Set(filled), faults = [];
  for (const place of places) if (!present.has(place)) faults.push({reason: 'place-unfilled', place});
  for (const part of unsupported) faults.push({reason: 'unsupported-part', part});
  for (const soul of stuck) faults.push({reason: 'soul-stuck', soul});
  for (const hit of landedOn) faults.push({reason: 'part-on-soul', ...hit});
  return {pass: faults.length === 0, faults, filled: places.filter(p => present.has(p)).length, of: places.length, closeness};
}

export async function runJoinedBuild({prepare, participants, observe, timeoutMs = 900_000,
  everyMs = 1000, now = Date.now, sleep = ms => new Promise(resolve => setTimeout(resolve, ms)),
  record = () => {}}) {
  const setup = await prepare();
  const names = participants.map(seat => seat.name);
  if (new Set(names).size !== names.length || names.some(name => setup.setupActors.includes(name)))
    throw new Error('setup actors and measured participants must be distinct');
  const started = now();
  const joins = await joinBuild(participants, setup.activity);
  let observed, judged;
  for (;;) {
    observed = await observe(setup);
    judged = judgeBuild({places: setup.places, ...observed});
    record({ms: now() - started, ...judged});
    if (judged.pass || judged.faults.some(fault => fault.reason !== 'place-unfilled') || now() - started >= timeoutMs) break;
    await sleep(everyMs);
  }
  return {...judged, ms: now() - started, setupActors: setup.setupActors, participants: names,
    joins: joins.length, observation: observed};
}
