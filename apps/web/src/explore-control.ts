import type {WorldViewerState} from './WorldViewer.ts';
/** V1: Explore first appears once the live view is ready, then stays mounted through a later loading or reconnect blip
 *  (a scene re-mount after a new welcome, a frame gap, an asset download). Unmounting it there closed an open Explore dialog
 *  and swallowed the click that had just opened it. History playback still hides it, and a pick made during a blip is
 *  answered by the dialog's own "unavailable right now" note. `seen`: Explore has been shown on this page before (the
 *  caller keeps it through history playback, so returning to live shows it again whatever the view's state then).
 *  A lost graphics context never hides it (0.156: a GPU runner lost its context, and Explore stayed hidden after history). */
export function exploreAvailable(seen:boolean,state:Pick<WorldViewerState,'presentation'|'loading'|'unavailableReason'>|null):boolean{
 if(!state||state.presentation!=='live')return false;
 return seen||!state.loading&&(!state.unavailableReason||GRAPHICS_LOST.test(state.unavailableReason));
}
/** The viewer's reason while its graphics context is lost (LiveWorld's webglcontextlost handler). */
export const GRAPHICS_LOST=/graphics context was lost/;
/** The result Enter picks: the first one shown (Souls are listed above locations); nothing for an empty search. */
export function firstExploreResult<S,L extends {id:string}>(query:string,souls:readonly S[],locations:readonly L[]):{kind:'soul';soul:S}|{kind:'place';id:string}|null{
 if(!query.trim())return null;
 return souls.length?{kind:'soul',soul:souls[0]!}:locations.length?{kind:'place',id:locations[0]!.id}:null;
}
