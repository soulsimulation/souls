// #6484 (#6832): the links the world publishes, as the soundscape reads them: who is at the end of a thing's link, who
// holds a thing, and where a body is. The camera's world (camera/follow-page.ts, its own chunk) reads the stream and
// sets it here; the sound layer (sound.ts) asks. A type import only, so neither chunk pulls in the other.
import type { LinkEnds } from './sound-plan.ts';

let current: LinkEnds | null = null;
/** Set by the page's reader of the stream; null when none reads it (`?camera=old`): rows are then heard at their thing. */
export function setLinkEnds(e: LinkEnds | null): void { current = e; }
export function linkEnds(): LinkEnds | null { return current; }
