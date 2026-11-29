/** Lightweight bridge into the current world's existing canonical resolver; no definitions or second catalog. */
import type {StoredDef} from '@souls/world-compiler';
import type {HeldEntry} from '../../../../mars/viewer/app/engine-view/held-entry.ts';
type HeldKind = {def:StoredDef;grip:[number,number,number];points:Record<string,{role:string;at:[number,number,number]}>;state:Record<string,boolean|number|string>};
type Resolver = (entry:HeldEntry)=>HeldKind|null;
let current:Resolver|null=null;
/** A stale world's cleanup cannot clear the replacement world's resolver. */
export function setHeldKindResolver(resolve:Resolver|null):()=>void {
  current=resolve;
  return ()=>{if(current===resolve)current=null;};
}
export const heldKindOf=(entry:HeldEntry):HeldKind|null=>current?.(entry)??null;

/** Preserve the existing old-page entity identity for imported and native nodes (one implementation, shared). */
export {entityId} from './entity-id.ts';
