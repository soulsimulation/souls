/** Additive BODY-v1 reader: recorded discrete state wins, including explicit legacy resets. */
export type RenderBody={family:'humanoid'|'floater';type?:'humanoid'|'ceramic'|'floater';model?:string;modelUrl?:string;radius?:number;hoverHeight?:number;params?:Record<string,string|number>;motion?:import('../../engine/bodies/motion.ts').BodyMotion;
 /** #5775: how far the new engine's own pose holds this body above its ground point (m, the kind's `hover`). */
 poseLift?:number};
/** #5775: the new engine holds a hovering body's pose at its hover height, while this page's renderers, labels and ring
 *  start from the ground point and lift a floater themselves. The body's catalogue record names that height
 *  (`poseLift`); the ground point is the pose less it. 0 for any other record, and while the body is in a slot: a slot
 *  (a seat, a bed, a standing place such as a dance floor's) holds the body at its slot point, not at its hover.
 *  #5979, #7796: the take's `inSlot` says when (the world's newest sample has the body at a slot's point); a record
 *  without it (an older take) goes by the activity's name, `sit`. The take blends it from 0 to 1 over the one tick in
 *  which the world moves the body into the slot, as it blends the pose, so the lift taken off is the same share of it
 *  and the ground point never steps. */
export function poseLift(body:RenderBody|null,activity?:string,state?:Readonly<Record<string,unknown>>):number{
 const lift=body?.poseLift,v=state?.inSlot;
 const inSlot=typeof v==='number'&&Number.isFinite(v)?Math.min(Math.max(v,0),1):typeof v==='boolean'?+v:activity==='sit'?1:0;
 return typeof lift==='number'&&lift>0&&lift<=3?lift*(1-inSlot):0;
}
/** #5775: `entities` with each one's pose put on its ground point (poseLift); untouched entries are kept as they are. */
export function groundPoses<E extends {p:readonly number[];activity?:string;state?:Readonly<Record<string,unknown>>}>(entities:Record<string,E>,records:Readonly<Record<string,{body?:unknown}|undefined>>):Record<string,E>{
 for(const [id,e] of Object.entries(entities)){
  const lift=poseLift(recordedBody(records[id]?.body,e.state??{}),e.activity,e.state);
  if(lift)entities[id]={...e,p:[e.p[0],e.p[1]-lift,e.p[2]]};
 }
 return entities;
}
/** #7821: a hovering body is drawn at the hover the world publishes (its record's `poseLift`, the kind's `hover`), in
 *  every slot: the page keeps no hover number of its own beside it. A record without one (the old engine's) keeps its
 *  `hoverHeight`. */
export function recordedBody(fallback:unknown,state:Readonly<Record<string,unknown>>):RenderBody|null{
 const value=Object.hasOwn(state,'body')?state.body:fallback;
 if(!value||typeof value!=='object'||Array.isArray(value))return null;const b=value as Record<string,unknown>;
 if(b.family!=='humanoid'&&b.family!=='floater')return null;
 const lift=b.poseLift;
 return(b.family==='floater'&&typeof lift==='number'&&lift>0&&lift<=3&&b.hoverHeight!==lift?{...b,hoverHeight:lift}:b)as RenderBody;
}
/** Only public hash-addressed, same-origin admission URLs become model requests. Any world slug the launcher can mint
 * (registry SLUG_RE) is admitted: uploads on /w/<launcher-slug> are stored with that prefix. */
export function admittedBodyUrl(value:unknown,worldPath=''):string|null{
 if(typeof value!=='string')return null;
 if(/^\/v1\/edge\/body\/assets\/body_[a-f0-9]{64}\.glb$/.test(value))return worldPath+value;
 if(/^\/w\/[a-z][a-z0-9-]{0,31}\/v1\/edge\/body\/assets\/body_[a-f0-9]{64}\.glb$/.test(value))return value;
 return null;
}
