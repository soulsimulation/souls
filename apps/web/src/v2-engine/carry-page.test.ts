import test from'node:test';import assert from'node:assert/strict';import{CarriedParts,bundledEntries}from'./take-parts.ts';import{carryPageAt,carryOwnerBetween,carryHeadingAt,setCarryPage,setNativeBodyEntities}from'./carry-page.ts';import{sampleTake}from'../../../../mars/viewer/engine/take/replay.ts';import type{Take}from'../../../../mars/viewer/engine/take/types.ts';import{chunkOf,TICK_US}from'./takes.ts';import{entityId}from'./creator-kinds.ts';import{worldPoint}from'./recorded-carry.ts';import type{NodeRec,PartRec,SampleRec}from'./source/source.ts';import type{CarryGrips,CrewMember}from'./source/carry-record.ts';
const Q=2**30,I:[number,number,number,number]=[Q,0,0,0];
const n=(id:string,parent:string|null,extra:Partial<NodeRec>={}):NodeRec=>({id,parent,kind:'fixture:part',slot:null,pos:[0,0,0],rot:I,at:null,...extra});
const member=(body:string):CrewMember=>({body,role:'souls:side',soul:'s-'+body,link:'l-'+body,intent:'i-'+body});
function fixture(){const parts=new CarriedParts({apply:()=>{}},bundledEntries({load:{kind:'fixture:part',points:{grip:{role:'grip',at_mm:[0,0,0]}},geometry:{bounds_mm:[1000,1000,3000]}}})),members=Array.from({length:6},(_,i)=>member('body'+i)),byBody=new Map(members.map(m=>[m.body,'draw-'+m.body]));parts.receive({t:'snapshot',s:{nodes:[n('ground',null),n('crew','ground',{slots:[[1,0,0,0]]}),n('load','crew',{slot:1}),...members.map(m=>n(m.body,'ground',{kind:'souls:body',soul:m.soul}))],removed:[]}});const grips=(sinceUs:number,bodyCount=6,phase='souls:carry'):CarryGrips=>({crew:'crew',load:'load',phase,sinceUs,holds:members.slice(0,bodyCount).map((m,i)=>({body:m.body,grip:'point:grip'+i,gripUm:[0,0,i*200000],handsUm:[[0,0,i*200000-100000],[0,0,i*200000+100000]]}))});const feed=(p:Partial<PartRec>)=>parts.receive({t:'part',p:{number:1,from:0,to:1000000,nodes:[],removed:[],samples:[],hash:true,...p}});return{parts,members,byBody,grips,feed};}
test('all six independent members use exact same-clock native load orientation and stable anatomical targets',()=>{const{parts,members,byBody,grips,feed}=fixture(),samples:SampleRec[]=[['crew','ground',null,0,1000000,0,0,I],['crew','ground',null,1000000,1000000,0,0,[0,0,Q,0]]];feed({samples,carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:grips(0)}]});const f=carryPageAt(500000,byBody,parts)!;assert.deepEqual(f.errors,[]);assert.equal(Object.keys(f.bodies).length,6);const p=f.loads[entityId('load')];assert.deepEqual(p.p,[1,0,0]);for(const h of f.observations[0].grips.holds){const body=f.bodies[byBody.get(h.body)!];assert.deepEqual(body.hands.left,worldPoint(p,h.handsUm[body.order[0]]));assert.deepEqual(body.hands.right,worldPoint(p,h.handsUm[body.order[1]]));}assert.equal(f.evidence.load?.at,500000);});
test('explicit contact release can retain crew membership; leave fades only the departing body',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:grips(0)},{at:100000,node:'crew',grips:grips(100000,5)}]});const released=carryPageAt(150000,byBody,parts)!;assert.deepEqual(released.errors,[]);assert.equal(released.observations[0].members!.length,6);assert.equal(Object.values(released.bodies).filter(b=>b.phase!=='souls:released').length,5);assert.equal(released.bodies['draw-body5'].phase,'souls:released');feed({carryChanges:[{at:250000,node:'crew',grips:grips(250000)}]});feed({from:500000,to:1000000,carryChanges:[{at:500000,node:'crew',members:members.slice(0,5)},{at:500000,node:'crew',grips:grips(500000,5)}]});const f=carryPageAt(600000,byBody,parts)!;assert.deepEqual(f.observations[0].members?.map(m=>m.body),members.slice(0,5).map(m=>m.body));assert.equal(f.bodies['draw-body0'].weight,1);assert(Math.abs(f.bodies['draw-body5'].weight-2/3)<1e-12);assert.equal(f.bodies['draw-body5'].phase,'souls:released');assert(carryOwnerBetween('draw-body5',.6,.6,byBody,parts));assert(!carryPageAt(900000,byBody,parts)!.bodies['draw-body5']);assert.equal(carryPageAt(250000,byBody,parts)!.observations[0].members?.length,6,'random seek preserves prior membership');});
test('an expired native timed phase and an unknown frame cannot silently keep contact ownership',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:{...grips(0,6,'souls:set-in'),untilUs:500000}}]});assert(carryPageAt(600000,byBody,parts)!.errors.some(e=>e.startsWith('expired-phase:')));assert.equal(Object.keys(carryPageAt(600000,byBody,parts)!.bodies).length,0);feed({nodes:[n('load','unknown')],carryChanges:[{at:1000000,node:'crew',grips:grips(1000000)}]});assert(carryPageAt(1000000,byBody,parts)!.errors.includes('load-frame:load'));});

test('a load removed later remains depicted and contact-bound at its earlier recorded clock',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:grips(0)}]});feed({from:2e6,to:2e6,removed:['load']});const before=carryPageAt(5e5,byBody,parts)!;assert.deepEqual(before.errors,[]);assert(before.loads[entityId('load')]);assert.equal(Object.keys(before.bodies).length,6);assert(before.evidence.load);assert(carryPageAt(3e6,byBody,parts)!.errors.includes('load-frame:load'));});


test('preparation is seek-deterministic, never an early active phase, and resets with a new baseline',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:1000000,node:'crew',members},{at:1000000,node:'crew',grips:grips(1000000)}]});const a=carryPageAt(850000,byBody,parts)!;assert.equal(a.observations.length,0);assert.equal(a.preparations.length,1);assert.equal(Object.keys(a.bodies).length,6);assert(Object.values(a.bodies).every(b=>b.preparing&&b.weight===.5));assert.equal(carryPageAt(600000,byBody,parts)!.preparations.length,0);assert.equal(carryPageAt(1000000,byBody,parts)!.bodies['draw-body0'].weight,1);assert.deepEqual(carryPageAt(850000,byBody,parts),a);parts.receive({t:'snapshot',s:{nodes:[n('ground',null)],removed:[]}});assert.deepEqual(carryPageAt(850000,byBody,parts)!.preparations,[]);});
test('a body in an unreleased hold is drawn at the world\'s own turn, walking; before the hold, after it lets go and steps away, and any other body, are not',()=>{const{parts,members,byBody,grips,feed}=fixture(),h=Math.SQRT1_2*Q,turned:[number,number,number,number]=[h,0,h,0];
 // body0 walks +x at 1 m/s turned a quarter turn by the world (heading -pi/2 as bridge.ts reads it); the hold is 1 s to 3 s
 const samples:SampleRec[]=[['body0','ground',null,0,0,0,0,I],['body0','ground',null,1000000,1000000,0,0,turned],['body0','ground',null,3000000,3000000,0,0,turned]];
 feed({to:4000000,samples,carryChanges:[{at:1000000,node:'crew',members},{at:1000000,node:'crew',grips:grips(1000000,2)},{at:3000000,node:'crew',grips:grips(3000000,2,'souls:released')}]});
 assert(Math.abs(carryHeadingAt('draw-body0',900000,byBody,parts)!+.9*Math.PI/2)<1e-9,'preparation consumes the world turn at this clock, not the future hold turn');assert.equal(carryHeadingAt('draw-body0',600000,byBody,parts),null);
 assert.equal(carryHeadingAt('draw-body0',700000,byBody,parts,0),0,'preparation starts at ordinary facing');assert(Math.abs(carryHeadingAt('draw-body0',850000,byBody,parts,0)!+.85*Math.PI/4)<1e-9,'preparation eases toward current recorded facing');
 assert(Math.abs(carryHeadingAt('draw-body0',2000000,byBody,parts)!+Math.PI/2)<1e-9);assert(Math.abs(carryHeadingAt('draw-body0',3500000,byBody,parts)!+Math.PI/2)<1e-9,'let go and standing where it did: still the world\'s turn');
 feed({from:4000000,to:5000000,samples:[['body0','ground',null,4000000,3000000,0,0,turned],['body0','ground',null,5000000,4000000,0,0,turned]]});assert.equal(carryHeadingAt('draw-body0',4500000,byBody,parts),null,'stepped away: its travel again');
 assert.equal(carryHeadingAt('draw-body5',2000000,byBody,parts),null,'not in the hold');assert.equal(carryHeadingAt('draw-nobody',2000000,byBody,parts),null);
 // through takes.ts: the live take's chunk has the carrier at the world's turn while its travel heading is 0
 const body={entity:'draw-body0',soul:'s',name:'A',heading:0,samples:[0,1,2,3].map(k=>({at:k*1e6,p:[k*1000,0,0] as [number,number,number]}))},tick=(us:number)=>Math.round(us/TICK_US),frame={rulesVersion:'test/1',datetime:'2026-06-01T12:00:00.000Z'};
 const yawAt=(us:number)=>sampleTake(chunkOf([body],tick(us),frame).take as unknown as Take,0).entities['draw-body0'].yaw;
 assert(Math.abs(yawAt(2000000))<.002,'no feed set: its travel');setNativeBodyEntities(byBody);setCarryPage(parts);
 try{assert(Math.abs(yawAt(2000000)+Math.PI/2)<.002,'held: the world\'s turn');assert(Math.abs(yawAt(500000))<.002,'before the hold: its travel');}finally{setCarryPage(null);setNativeBodyEntities(new Map());}
 assert(Math.abs(yawAt(2000000))<.002,'the feed gone: its travel again');
});

test('a raise\'s hands are placed by rule each frame: the lifter where its post is 1.9 m up or at its top, the footer 0.4 m up; carried on into its hold, re-said holds are the world\'s',()=>{
 const parts=new CarriedParts({apply:()=>{}},bundledEntries({u:{kind:'fixture:upright',points:{foot:{role:'contact',at_mm:[0,0,0]},grip_high:{role:'grip',at_mm:[0,1999,0]}},geometry:{bounds_mm:[1219,2438,76]}}}));
 const lifter=member('lifter'),footer=member('footer'),byBody=new Map([[lifter.body,'draw-lifter'],[footer.body,'draw-footer']]);
 parts.receive({t:'snapshot',s:{nodes:[n('ground',null),n('crew','ground',{slots:[[1,0,0,0]]}),n('upright','crew',{slot:1,kind:'fixture:upright'}),n(lifter.body,'ground',{kind:'souls:body',soul:lifter.soul}),n(footer.body,'ground',{kind:'souls:body',soul:footer.soul})],removed:[]}});
 const h=Math.round(Q*Math.SQRT1_2),lying:[number,number,number,number]=[h,h,0,0];
 const holds=[{body:lifter.body,grip:'point:grip_high',gripUm:[0,1999000,0]as[number,number,number],handsUm:[[572000,2338000,0],[572000,2438000,0]]as[[number,number,number],[number,number,number]]},
  {body:footer.body,grip:'point:foot',gripUm:[0,0,0]as[number,number,number],handsUm:[[-572000,300000,0],[-572000,500000,0]]as[[number,number,number],[number,number,number]]}];
 const g=(phase:string,sinceUs:number,hs=holds):CarryGrips=>({crew:'crew',load:'upright',phase,sinceUs,holds:hs});
 const samples:SampleRec[]=[['crew','ground',null,0,0,0,0,lying],['crew','ground',null,6000000,0,0,0,I]];
 parts.receive({t:'part',p:{number:1,from:0,to:10000000,nodes:[],removed:[],samples,hash:true,carryChanges:[{at:0,node:'crew',members:[lifter,footer]},{at:0,node:'crew',grips:g('souls:raise',0)},{at:6000000,node:'crew',grips:g('souls:held',6000000)}]}as PartRec});
 const hands=(at:number,who='draw-lifter')=>{const f=carryPageAt(at,byBody,parts)!;assert.deepEqual(f.errors,[]);const b=f.bodies[who];return[b.hands.left,b.hands.right].map(p=>p[1]).sort((a,b)=>a-b);};
 const near=(a:number[],b:number[])=>assert(a.every((v,i)=>Math.abs(v-b[i])<1e-6),`${a} vs ${b}`);
 near(hands(0),[0,0]);// lying: its post's top, 2.34 to 2.44 m along it, flat on the ground
 const up=hands(6000000);near(up,[1.8,2.0]);near(hands(8000000),[1.8,2.0]);// standing, and held: where the post is 1.9 m up
 near(hands(6000000,'draw-footer'),[.3,.5]);
 // part way (the slerp's middle, 45 degrees): the post's top is 1.72 m up, lower than 1.9 m, so the hands are at its top
 const mid=hands(3000000),top=2.438*Math.SQRT1_2;near(mid,[2.338*Math.SQRT1_2,top]);
 // the world says the hold again with its own hands: those are drawn
 const own=[{...holds[0],handsUm:[[572000,1000000,0],[572000,1300000,0]]as[[number,number,number],[number,number,number]]},holds[1]];
 parts.receive({t:'part',p:{number:2,from:10000000,to:11000000,nodes:[],removed:[],samples:[],hash:true,carryChanges:[{at:10000000,node:'crew',grips:g('souls:held',10000000,own)}]}as PartRec});
 near(hands(10500000),[1.0,1.3]);
});
test('a held frame seated half turned in its slot: the world\'s hold points go through its seated pose, the half turn included, onto its outer face',()=>{
 const parts=new CarriedParts({apply:()=>{}},bundledEntries({u:{kind:'fixture:upright',points:{foot:{role:'contact',at_mm:[0,0,0]}},geometry:{bounds_mm:[1219,3658,76]}}}));
 const a=member('a'),b=member('b'),byBody=new Map([[a.body,'draw-a'],[b.body,'draw-b']]);
 // the bay at z 20 m, its slot 2 at z +1.448 m (its side away from slot 1); the frame seated there turned a half turn about y
 parts.receive({t:'snapshot',s:{nodes:[n('ground',null),n('bay','ground',{pos:[0,0,20000000],slots:[[1,0,0,-1448],[2,0,0,1448]]}),n('crew','ground'),n('frame','bay',{slot:2,kind:'fixture:upright',rot:[0,0,Q,0]}),n(a.body,'ground',{kind:'souls:body',soul:a.soul}),n(b.body,'ground',{kind:'souls:body',soul:b.soul})],removed:[]}});
 const hold=(body:string,x:number)=>({body,grip:x>0?'point:grip_high':'point:foot',gripUm:[0,0,0]as[number,number,number],handsUm:[[x,1050000,-38000],[x,1350000,-38000]]as[[number,number,number],[number,number,number]]});
 parts.receive({t:'part',p:{number:1,from:0,to:1000000,nodes:[],removed:[],samples:[],hash:true,carryChanges:[{at:0,node:'crew',members:[a,b]},{at:0,node:'crew',grips:{crew:'crew',load:'frame',phase:'souls:held',sinceUs:0,holds:[hold(a.body,571500),hold(b.body,-571500)]}}]}as PartRec});
 const f=carryPageAt(500000,byBody,parts)!;assert.deepEqual(f.errors,[]);
 for(const[who,x]of[['draw-a',-.5715],['draw-b',.5715]]as const)for(const p of[f.bodies[who].hands.left,f.bodies[who].hands.right]){
  assert(Math.abs(p[0]-x)<1e-9,`${who} x ${p[0]}`);assert(Math.abs(p[2]-(20+1.448+.038))<1e-9,`${who} on the outer face, beyond the slot: z ${p[2]}`);}
});
test('#5568: the carry page reads only load-kind nodes, and a kind defined after its node arrived joins them',()=>{
 const parts=new CarriedParts({apply:()=>{}},bundledEntries({load:{kind:'fixture:part',points:{grip:{role:'grip',at_mm:[0,0,0]}},geometry:{bounds_mm:[1000,1000,3000]}}})),byBody=new Map<string,string>();
 parts.receive({t:'snapshot',s:{nodes:[n('ground',null,{kind:'fixture:ground'}),n('beam','ground',{pos:[1000000,0,0]}),n('late','ground',{kind:'fixture:late@2',pos:[2000000,0,0]}),n('tree','ground',{kind:'fixture:tree'})],removed:[]}});
 assert.deepEqual(Object.keys(carryPageAt(500000,byBody,parts)!.loads),[entityId('beam')]);
 const entry=new TextEncoder().encode(JSON.stringify({kind:'fixture:late',points:{grip:{role:'grip',at_mm:[0,0,0]}}}));
 parts.receive({t:'part',p:{number:1,from:0,to:1000000,nodes:[{...n('def-late','ground',{kind:'fixture:definition'}),defines:'fixture:late',entry}],removed:[],samples:[],hash:true}as unknown as PartRec});
 const f=carryPageAt(500000,byBody,parts)!;assert.deepEqual(f.errors,[]);
 assert.deepEqual(Object.keys(f.loads).sort(),[entityId('beam'),entityId('late')].sort());
 assert.deepEqual(f.loads[entityId('late')].p,[2,0,0]);
});

test('an identical HELD handoff after sampled RAISE keeps the recorded endpoint instead of legacy raise rules',()=>{
 const {parts,members,byBody,grips,feed}=fixture();
 const start=grips(0,2,'souls:raise');start.holds[0].grip='point:foot';
 const end={...start,untilUs:1000000,holds:start.holds.map(h=>({...h,handsUm:[[0,1050000,0],[0,1350000,0]] as [[number,number,number],[number,number,number]]}))};
 const held={...end,phase:'souls:held',sinceUs:1000000,untilUs:undefined};
 feed({to:2000000,carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:start},
  {at:1000000,node:'crew',grips:end},{at:1000000,node:'crew',grips:held}]});
 for(const at of [999999,1000000,1000001,1500000]){
  const page=carryPageAt(at,byBody,parts)!;assert.deepEqual(page.errors,[]);
  for(const body of Object.values(page.bodies))for(const side of ['left','right'] as const)
   assert(Math.abs(body.hands[side][1]-end.holds[0].handsUm[body.order[side==='left'?0:1]][1]/1e6)<.00001,`${side} at ${at} retains sampled endpoint`);
 }
});
