import { DRAWS } from '../../../../apps/web/src/v2-engine/draws.generated.ts';
/** #6028: the one-hand gestures of the page's moves (take-gestures.ts) whose pose is drawn on one arm, right-handed in
 *  activityFrame; drawn on the arm the world's record names (a point is aimed on its own recorded arm, humans.ts). Not a
 *  handshake or a high-five: their moves touch with the right hand (content/moves, contact hand_right) while the engine
 *  records an unaimed move on the first free hand, the left, so they stay drawn on the right arm. On its own, without
 *  imports but the drawing files' data, so the take code reads it without the pose code. #6486: a drawing made of keys
 *  with a goal for the right hand alone (content/draws) is one too, by its activity id. */
export const ONE_HAND_GESTURES: ReadonlySet<string> = new Set(['wave', 'touch', 'operate', 'reach',
  ...Object.entries(DRAWS).filter(([, d]) => d.keys?.every((k) => k.hands && !k.hands[0] && k.hands[1])).map(([, d]) => d.activity!)]);
