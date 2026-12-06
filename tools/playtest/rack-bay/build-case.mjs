// Joined-build case: participants issue one command each; observations never
// become commands. World setup belongs to the creator before the measured run.
// Only the final successful native intent receipt completes a join/proposal.
// Creator and birth responses have separate contracts and do not use this gate.
export function completedIntent(answer) {
  if (answer?.ok !== true || answer.phase !== 'done' || answer.stillRunning === true)
    throw new Error(`intent not completed: ${answer?.code ?? answer?.reason ?? answer?.refused ?? answer?.phase ?? 'no-final-receipt'}`);
  return answer;
}

export async function joinBuild(seats, activity) {
  const receipts = [];
  for (const seat of seats) {
    const answer = await seat.command('join', activity);
    completedIntent(answer);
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

export async function runJoinedBuild({prepare, participants, observe, preparationOnly = false, timeoutMs = 900_000,
  everyMs = 1000, now = Date.now, sleep = ms => new Promise(resolve => setTimeout(resolve, ms)),
  record = () => {}}) {
  const setup = await prepare();
  if (preparationOnly) return {mode: 'preparation-only', prepared: true, joins: 0, setupActors: setup.setupActors, places: setup.places};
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

// Compatible loose parts are interchangeable. Only parts staged for this run
// count, and only while seated in the corresponding numbered plan slot.
export function filledPlaces(plan, planId, staged, nodes) {
  return Object.entries(plan.slots).filter(([, slot], i) => [...nodes.values()].some(node =>
    staged.has(node.id) && node.parent === planId && node.slot === i + 1 &&
    slot.kinds.includes(String(node.kind).split('@')[0]))).map(([name]) => name);
}
