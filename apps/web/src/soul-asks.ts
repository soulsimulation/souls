// #6518: three short things an owner can ask its Soul, under an empty message box. They never name a thing, a seat or a
// place, so they can never name scenery or a taken seat (#6417): only another Soul's name is filled in, rendered as text.
import {local} from './browser-storage.ts';
import {newest,readBody,type Body} from './soul-state.ts';

export const ASK_LOOK='Look around and tell me what you can do here.';
export const ASK_WALK='Walk somewhere new and tell me what you find.';
export const ASK_TRY='Find something you can use and try it.';
/** The asks show until the owner has sent this Soul this many messages in this page (typed or tapped). */
export const ASK_SENDS=3;
const nameOf=(v:unknown)=>typeof v==='string'?v.replace(/[\u0000-\u001f\u007f-\u009f]+/g,' ').replace(/\s{2,}/g,' ').trim().slice(0,80):''; // eslint-disable-line no-control-regex

/** `others`: the other awake Souls, nearest first (name only). */
export function soulAsks({others}:{others:readonly {name?:string}[]}):string[]{
 const name=others.map(o=>nameOf(o.name)).find(Boolean);
 return [ASK_LOOK,name?`Go and say hello to ${name}.`:ASK_WALK,ASK_TRY];
}

type Other={id:string;name?:string;body?:unknown;entityId?:string};
/** The other Souls that are awake (an idle body is awake; an unknown one is not counted), nearest to `self` first where
 *  both places are known, else in the list's own order. */
export function awakeOthers(selfId:string,souls:Iterable<Other>,bodies:ReadonlyMap<string,Body>,at:(s:Other)=>readonly number[]|null|undefined):Other[]{
 const list=[...souls],self=list.find(s=>s.id===selfId),here=self?at(self):null;
 const awake=list.filter(s=>{if(s.id===selfId)return false;const b=newest(readBody(s.body),bodies.get(s.id)??null);return b?.state==='awake'||b?.state==='idle';});
 if(!here)return awake;
 const d=(s:Other)=>{const p=at(s);return p?Math.hypot(p[0]-here[0],p[2]-here[2]):Infinity;};
 return awake.map((s,i)=>({s,i,d:d(s)})).sort((a,b)=>a.d-b.d||a.i-b.i).map(x=>x.s);
}

// Sends this page made, per box (a remount keeps the count); the "×" per Soul in localStorage, or for the page only.
const sent=new Map<string,number>(),closedHere=new Set<string>();
const KEY='sim.asks.closed.';
export const asksSent=(key:string)=>sent.get(key)??0;
export const countAskSend=(key:string)=>{const n=asksSent(key)+1;sent.set(key,n);return n;};
export function asksClosed(key:string):boolean{
 if(closedHere.has(key))return true;
 try{return local()?.getItem(KEY+key)==='1';}catch{return false;}
}
export function closeAsks(key:string){
 closedHere.add(key);
 try{local()?.setItem(KEY+key,'1');}catch{/* storage blocked or full: hidden for this page only (#6355) */}
}
