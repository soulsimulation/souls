import assert from 'node:assert/strict';
import {test} from 'node:test';
import {WorldDirector,TIER2_AFTER,MIN_CUT,THING_EVERY,type DirectorInput,type DirectorChoice,type Landmark} from '../src/WorldDirector.ts';
import {stories,type Story,type StoryActivity} from '../src/camera/broadcast-interest.ts';
import {Events,PER_PART,type EventBody} from '../src/camera/broadcast-events.ts';
import {WorldFacts,type Change} from '../src/camera/world-facts.ts';
import type {NodeRec} from '../src/v2-engine/source/source.ts';

// #6510: eventful Souls. Tier-2 stories (a Soul and a thing) and tier-4 (a thing alone) in the director, made as the
// stage makes them: what the world says changed (world-facts.ts) and who is near (broadcast-events.ts).
const L:Landmark[]=[{id:'commons',label:'Commons',p:[35,20,35],target:[8,1,0]},{id:'market',label:'Market',p:[83,12,42],target:[70,1,29]}];
const body=(id:string,x:number,z:number,activity='idle')=>({id,p:[x,0,z],activity});
type Scene=(t:number)=>{input:Omit<DirectorInput,'stories'>;activities?:StoryActivity[];changes?:Change[];reserved?:Record<string,string>;closed?:boolean};
/** One change of thing `id` at (x, z), told at part `at`. */
const change=(id:string,what:Change['what'],x:number,z:number,at:number):Change=>({id,what,at,t:at*1e6,place:[x,0,z]});
/** Runs a director over a scene every 0.25 s, the stories made as the stage makes them (tier 1, then the events);
 *  each step's choice and the stories told. */
function film(d:WorldDirector,scene:Scene,from:number,to:number){
  let before:Story[]|null=null;const ev=new Events(),out:{t:number;c:DirectorChoice|null;told:Story[]}[]=[];
  for(let t=from;t<to;t+=.25){
    const {input,activities=[],changes=[],reserved={},closed}=scene(t);
    before=stories({activities,bodies:input.bodies,speaking:input.speaking,now:t,before});
    const bodies:EventBody[]=input.bodies.map(b=>({id:b.id,p:b.p,walking:/walk/.test(b.activity??''),reserved:reserved[b.id]?{id:reserved[b.id],p:null}:null}));
    const told=[...before,...ev.update({changes,bodies,now:t})];
    out.push({t,c:d.choose({...input,stories:told,...(closed?{closed}:{})}),told});
  }
  return out;
}
const keys=(xs:{c:DirectorChoice|null}[])=>xs.map(x=>x.c?.key??'none').filter((k,i,a)=>a[i-1]!==k);
/** The changes told at exactly one step (a part read at time `at`). */
const once=(at:number,...cs:Change[])=>(t:number)=>Math.abs(t-at)<.01?cs:[];

test('#6510 A2: a lamp switched by a Soul is chosen within one decision when no tier-1 story is fresh', () => {
  const lamp=once(20,change('lamp','state',1,0,1));
  const scene:Scene=t=>({input:{bodies:[body('a',0,0,'idle'),body('w',30,30,'walk')],speaking:new Map(),now:t,landmarks:L},changes:lamp(t)});
  const shot=film(new WorldDirector(5,{cast:true,stories:true}),scene,0,40);
  const at=shot.find(x=>x.t>=20)!;
  assert.equal(at.c?.key,'change:lamp','the decision that reads the change takes it: '+keys(shot).join());
  const c=at.c!;assert.ok(c.kind==='subjects'&&c.tier===2&&c.why==='state changed'&&c.focus==='a');
  assert.equal(keys(shot).filter(k=>k==='change:lamp').length,1,'covered once');
  // a Soul holding the thing's reservation is in the story, wherever it stands (3 m is the reach otherwise)
  const far:Scene=t=>({input:{bodies:[body('a',0,0,'idle'),body('h',6,0,'idle')],speaking:new Map(),now:t,landmarks:L},changes:once(20,change('lamp','state',8,0,1))(t),reserved:{h:'lamp'}});
  const held=film(new WorldDirector(5,{cast:true,stories:true}),far,0,30).find(x=>x.t>=20)!.c;
  assert.ok(held?.kind==='subjects'&&held.key==='change:lamp'&&held.focus==='h',JSON.stringify(held));
});

test('#6513: a tier-2 story takes the camera from Souls together once they have had TIER2_AFTER, close beat or not', () => {
  // b and c dance together from the start; a switches the lamp at 12 s, while the dance is on screen
  const run=(closeAt:number)=>film(new WorldDirector(7,{cast:true,stories:true}),t=>({
    input:{bodies:[body('a',20,0,'idle'),body('b',0,0,'dance'),body('c',1,0,'dance')],speaking:new Map(),now:t,landmarks:[]},
    activities:[{id:'dance',started:true,members:[{body:'b'},{body:'c'}]}],changes:once(12,change('lamp','state',21,0,1))(t),closed:t>=closeAt}),0,30);
  const never=run(Infinity),taken=never.find(x=>x.c?.key==='change:lamp');
  assert.ok(taken&&taken.t>=12&&taken.t<=12.25,'taken at once, no close beat needed: '+taken?.t+' '+keys(never).join());
  // a fresh story of Souls together comes first: the lamp waits for it
  const fresh=film(new WorldDirector(7,{cast:true,stories:true}),t=>({
    input:{bodies:[body('a',20,0,'idle'),body('w',-30,0,'walk'),body('b',0,0,'dance'),body('c',1,0,'dance')],speaking:new Map(),now:t,landmarks:[]},
    activities:t>=11.5?[{id:'dance',started:true,members:[{body:'b'},{body:'c'}]}]:[],changes:once(12,change('lamp','state',21,0,1))(t)}),0,14);
  assert.notEqual(fresh.at(-1)!.c?.key,'change:lamp');
});

test('#6510 A2: a tier-2 story waits until the shot on screen has had TIER2_AFTER (#6513: 3 s) and the cut clock MIN_CUT', () => {
  // a lone dancer is on screen from 0 s; the lamp changes at 1 s (taken when both allow) or at 8 s (at once)
  const at=(when:number)=>{
    const shot=film(new WorldDirector(2,{cast:true,stories:true}),t=>({input:{bodies:[body('d',0,0,'dance'),body('a',20,0,'idle')],speaking:new Map(),now:t,landmarks:[]},
      changes:once(when,change('lamp','state',21,0,1))(t)}),0,14);
    assert.equal(shot[0].c?.key,'soul:d');
    return shot.find(x=>x.c?.key==='change:lamp')?.t;
  };
  const early=at(1),late=at(8),wait=Math.max(TIER2_AFTER,MIN_CUT);
  assert.ok(early!==undefined&&early>=wait&&early<=wait+.25,'at '+wait+' s: '+early);
  assert.ok(late!==undefined&&late>=8&&late<=8.25,'at once: '+late);
});

test('#6510 A3: a placed thing with Souls near beats a walker; an arrival is covered once', () => {
  const scene:Scene=t=>({input:{bodies:[body('a',0,0,'idle'),body('w',-30,10,'walk'),...(t>=40?[body('n',40,-20,'walk')]:[])],speaking:new Map(),now:t,landmarks:L},
    changes:once(20,change('crate','added',4,3,1))(t)});
  const shot=film(new WorldDirector(9,{cast:true,stories:true}),scene,0,70);
  const at=shot.find(x=>x.t>=20)!;
  assert.equal(at.c?.key,'made:crate','the made thing, at once: '+keys(shot).join());
  assert.ok(at.c?.kind==='subjects'&&at.c.why==='thing placed'&&at.c.tier===2);
  assert.ok(!shot.some(x=>x.t>=20&&x.t<28&&/:w$/.test(x.c?.key??'')),'never the walker while it is fresh');
  assert.equal(keys(shot).filter(k=>k==='arrival:n').length,1,'the arrival once: '+keys(shot).join());
  assert.ok(!keys(shot).some(k=>/^arrival:(a|w)$/.test(k)),'Souls there at the first look are no arrivals');
});

test('#6510 A4: a batch of 300 added nodes makes at most 3 stories', () => {
  const f=new WorldFacts(),Q=2**30;
  const node=(id:string,x:number):NodeRec=>({id,kind:'core/stone@1',parent:'ground',slot:null,pos:[x*1e6,0,0],rot:[Q,0,0,0],at:null});
  f.snapshot({removed:[],nodes:[{...node('ground',0),kind:'eden:ground@1',parent:null}]});
  const v=f.version;
  f.part({number:1,from:0,to:1e6,nodes:Array.from({length:300},(_,i)=>node('s'+i,i*.5)),removed:[],samples:[],hash:true});
  const ev=new Events(),bodies:EventBody[]=[{id:'a',p:[40,0,0],walking:false,reserved:null},{id:'b',p:[120,0,0],walking:false,reserved:null}];
  ev.update({changes:[],bodies,now:0});
  const told=ev.update({changes:f.changesSince(v),bodies,now:1});
  assert.equal(f.changesSince(v).length,200,'the facts keep 200');
  assert.ok(told.length<=PER_PART,`${told.length} stories`);
  assert.deepEqual(told.map(s=>s.key).sort(),['made:s239','made:s240','made:s241'],'the nearest to a Soul (of the 200 kept)');
});

test('#6510: a thing alone (no Soul within 10 m) is shown 6 to 8 s, from the page\'s camera for a thing, at most once a minute', () => {
  const lamps=(t:number)=>[...once(20,change('lamp','state',60,0,1))(t),...once(50,change('lamp','state',60,0,2))(t),...once(90,change('lamp','state',60,0,3))(t)];
  const shot=film(new WorldDirector(4,{cast:true,stories:true}),t=>({input:{bodies:[body('a',0,0,'idle')],speaking:new Map(),now:t,landmarks:L},changes:lamps(t)}),0,110);
  const runs=keys(shot).filter(k=>k==='thing:lamp');
  assert.equal(runs.length,2,'at 20 s, not at 50 s, again at 90 s: '+keys(shot).join());
  const on=shot.filter(x=>x.c?.key==='thing:lamp'&&x.t<40),len=on.at(-1)!.t-on[0].t+.25;
  assert.ok(len>=6&&len<=8.5,`${len} s`);
  const c=on[0].c!;assert.ok(c.kind==='landmark');
  assert.deepEqual([...c.landmark.target],[60,.8,0],'the page\'s aim at a thing (capture.ts)');
  assert.ok(THING_EVERY===60);
  // a Soul near: a change story, not a thing alone
  const near=film(new WorldDirector(4,{cast:true,stories:true}),t=>({input:{bodies:[body('a',59,0,'idle')],speaking:new Map(),now:t,landmarks:L},changes:once(20,change('lamp','state',60,0,1))(t)}),0,30);
  assert.ok(!keys(near).includes('thing:lamp')&&keys(near).includes('change:lamp'));
});

test('#6510: a fresh event in the place just filmed twice is still taken (the place-run bound is for the draw)', () => {
  const d=new WorldDirector(5,{cast:true,stories:true});
  d.remember({key:'soul:a',souls:['a'],t0:0,t1:5,scale:'M',move:'still',view:null,place:'0,0',tier:null});
  d.remember({key:'soul:b',souls:['b'],t0:5,t1:9,scale:'M',move:'still',view:null,place:'0,0',tier:null});
  const shot=film(d,t=>({input:{bodies:[body('a',1,3,'idle'),body('b',3,3,'idle')],speaking:new Map(),now:t,landmarks:L},changes:once(30,change('shrub','added',4,6,1))(t)}),10,40);
  assert.equal(shot.find(x=>x.t>=30)!.c?.key,'made:shrub',keys(shot).join());
});
