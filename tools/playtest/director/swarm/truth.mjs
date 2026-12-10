// What the swarm gate reads of a room: a seat's place path against a cast room's names. The seats' place and speech
// come from the engine's own truth (the new engine's `swarmTruth`, arena/new-engine/director.mjs); the old public Soul
// page reader (`worldTruth`, `/v1/edge/public/souls/<id>`) and its projections went with #7806.
const lc = (s) => String(s ?? '').toLowerCase();

/** placePath names (and ids) match any of room.match, case-insensitively. */
export function inRoom(placePath, room) {
  const names = (placePath ?? []).flatMap((p) => (typeof p === 'string' ? [p] : [p?.name, p?.id])).filter(Boolean).map(lc);
  return (room?.match ?? []).some((m) => names.some((n) => n.includes(lc(m))));
}
