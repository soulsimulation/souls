import test from'node:test';import assert from'node:assert/strict';import{CarriedParts,bundledEntries}from'./take-parts.ts';import{carryPageAt,carryOwnerBetween,carryHeadingAt,setCarryPage,setNativeBodyEntities}from'./carry-page.ts';import{sampleTake}from'../../../../mars/viewer/engine/take/replay.ts';import type{Take}from'../../../../mars/viewer/engine/take/types.ts';import{chunkOf,TICK_US}from'./takes.ts';import{entityId}from'./creator-kinds.ts';import{worldPoint}from'./recorded-carry.ts';import type{NodeRec,PartRec,SampleRec,SnapshotRec,Pointer}from'./source/source.ts';import type{CarryGrips,CrewMember}from'./source/carry-record.ts';
const Q=2**30,I:[number,number,number,number]=[Q,0,0,0];
const n=(id:string,parent:string|null,extra:Partial<NodeRec>={}):NodeRec=>({id,parent,kind:'fixture:part',slot:null,pos:[0,0,0],rot:I,at:null,...extra});
const member=(body:string):CrewMember=>({body,role:'souls:side',soul:'s-'+body,link:'l-'+body,intent:'i-'+body});
function fixture(){const parts=new CarriedParts({apply:()=>{}},bundledEntries({load:{kind:'fixture:part',points:{grip:{role:'grip',at_mm:[0,0,0]}},geometry:{bounds_mm:[1000,1000,3000]}}})),members=Array.from({length:6},(_,i)=>member('body'+i)),byBody=new Map(members.map(m=>[m.body,'draw-'+m.body]));parts.receive({t:'snapshot',s:{nodes:[n('ground',null),n('crew','ground',{slots:[[1,0,0,0]]}),n('load','crew',{slot:1}),...members.map(m=>n(m.body,'ground',{kind:'souls:body',soul:m.soul}))],removed:[]}});const grips=(sinceUs:number,bodyCount=6,phase='souls:carry'):CarryGrips=>({crew:'crew',load:'load',phase,sinceUs,holds:members.slice(0,bodyCount).map((m,i)=>({body:m.body,grip:'point:grip'+i,gripUm:[0,0,i*200000],handsUm:[[0,0,i*200000-100000],[0,0,i*200000+100000]]}))});const feed=(p:Partial<PartRec>)=>parts.receive({t:'part',p:{number:1,from:0,to:1000000,nodes:[],removed:[],samples:[],hash:true,...p}});return{parts,members,byBody,grips,feed};}
test('all six independent members use exact same-clock native load orientation and stable anatomical targets',()=>{const{parts,members,byBody,grips,feed}=fixture(),samples:SampleRec[]=[['crew','ground',null,0,1000000,0,0,I],['crew','ground',null,1000000,1000000,0,0,[0,0,Q,0]]];feed({samples,carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:grips(0)}]});const f=carryPageAt(500000,byBody,parts)!;assert.deepEqual(f.errors,[]);assert.equal(Object.keys(f.bodies).length,6);const p=f.loads[entityId('load')];assert.deepEqual(p.p,[1,0,0]);for(const h of f.observations[0].grips.holds){const body=f.bodies[byBody.get(h.body)!];assert.deepEqual(body.hands.left,worldPoint(p,h.handsUm[body.order[0]]));assert.deepEqual(body.hands.right,worldPoint(p,h.handsUm[body.order[1]]));}assert.equal(f.evidence.load?.at,500000);});
test('missing native pairs fail the complete crew check; leave retains independent membership and fades only the departing body',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:grips(0,5)}]});assert(carryPageAt(100000,byBody,parts)!.errors.includes('crew-contacts:crew'));feed({carryChanges:[{at:0,node:'crew',grips:grips(0)}]});feed({from:500000,to:1000000,carryChanges:[{at:500000,node:'crew',members:members.slice(0,5)},{at:500000,node:'crew',grips:grips(500000,5)}]});const f=carryPageAt(600000,byBody,parts)!;assert.deepEqual(f.observations[0].members?.map(m=>m.body),members.slice(0,5).map(m=>m.body));assert.equal(f.bodies['draw-body0'].weight,1);assert(Math.abs(f.bodies['draw-body5'].weight-2/3)<1e-12);assert.equal(f.bodies['draw-body5'].phase,'souls:released');assert(carryOwnerBetween('draw-body5',.6,.6,byBody,parts));assert(!carryPageAt(900000,byBody,parts)!.bodies['draw-body5']);assert.equal(carryPageAt(250000,byBody,parts)!.observations[0].members?.length,6,'random seek preserves prior membership');});
test('an expired native timed phase and an unknown frame cannot silently keep contact ownership',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:{...grips(0,6,'souls:set-in'),untilUs:500000}}]});assert(carryPageAt(600000,byBody,parts)!.errors.some(e=>e.startsWith('expired-phase:')));assert.equal(Object.keys(carryPageAt(600000,byBody,parts)!.bodies).length,0);feed({nodes:[n('load','unknown')],carryChanges:[{at:1000000,node:'crew',grips:grips(1000000)}]});assert(carryPageAt(1000000,byBody,parts)!.errors.includes('load-frame:load'));});

test('a load removed later remains depicted and contact-bound at its earlier recorded clock',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:grips(0)}]});feed({from:2e6,to:2e6,removed:['load']});const before=carryPageAt(5e5,byBody,parts)!;assert.deepEqual(before.errors,[]);assert(before.loads[entityId('load')]);assert.equal(Object.keys(before.bodies).length,6);assert(before.evidence.load);assert(carryPageAt(3e6,byBody,parts)!.errors.includes('load-frame:load'));});


test('preparation is seek-deterministic, never an early active phase, and resets with a new baseline',()=>{const{parts,members,byBody,grips,feed}=fixture();feed({carryChanges:[{at:1000000,node:'crew',members},{at:1000000,node:'crew',grips:grips(1000000)}]});const a=carryPageAt(850000,byBody,parts)!;assert.equal(a.observations.length,0);assert.equal(a.preparations.length,1);assert.equal(Object.keys(a.bodies).length,6);assert(Object.values(a.bodies).every(b=>b.preparing&&b.weight===.5));assert.equal(carryPageAt(600000,byBody,parts)!.preparations.length,0);assert.equal(carryPageAt(1000000,byBody,parts)!.bodies['draw-body0'].weight,1);assert.deepEqual(carryPageAt(850000,byBody,parts),a);parts.receive({t:'snapshot',s:{nodes:[n('ground',null)],removed:[]}});assert.deepEqual(carryPageAt(850000,byBody,parts)!.preparations,[]);});
test('a body in an unreleased hold is drawn at the world\'s own turn, walking; before the hold, after it lets go and steps away, and any other body, are not',()=>{const{parts,members,byBody,grips,feed}=fixture(),h=Math.SQRT1_2*Q,turned:[number,number,number,number]=[h,0,h,0];
 // body0 walks +x at 1 m/s turned a quarter turn by the world (heading -pi/2 as bridge.ts reads it); the hold is 1 s to 3 s
 const samples:SampleRec[]=[['body0','ground',null,0,0,0,0,I],['body0','ground',null,1000000,1000000,0,0,turned],['body0','ground',null,3000000,3000000,0,0,turned]];
 feed({to:4000000,samples,carryChanges:[{at:1000000,node:'crew',members},{at:1000000,node:'crew',grips:grips(1000000,2)},{at:3000000,node:'crew',grips:grips(3000000,2,'souls:released')}]});
 assert.equal(carryHeadingAt('draw-body0',900000,byBody,parts),null,'the hands prepare before the hold; the body is not yet held');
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

// Native retained Raise brackets, clock and identifiers neutralized; pose is the depicted-clock load pose.
for(const c of[
 {name:'first retained Raise',at:9236167,a:9200000,b:9250000,ys:[1550805,1550191],x:609500,p:[0,.00074620928,-1.508],q:[.9999516732024082,-.00983113725387216,0,0]},
 {name:'second retained Raise',at:9164196,a:9150000,b:9200000,ys:[1551830,1550797],x:-609500,p:[0,.00161537664,1.508],q:[.9997738281843548,.021267169007654248,0,0]},
])test(c.name+' draws interpolated published contacts at the depicted clock',()=>{
 const{parts,members,byBody,grips,feed}=fixture(),pose={p:c.p as [number,number,number],q:c.q as [number,number,number,number]};
 const sample=(y:number):CarryGrips=>({...grips(0,2,'souls:raise'),holds:members.slice(0,2).map((m,i)=>({body:m.body,grip:i?'point:foot':'point:grip_high',gripUm:[0,0,0],handsUm:i?[[-c.x,300000,0],[-c.x,500000,0]]:[[c.x,y,0],[c.x,y+200000,0]]}))});
 feed({from:0,to:10000000,nodes:[n('load','ground',{pos:pose.p.map(x=>x*1e6) as [number,number,number],rot:pose.q.map(x=>x*Q) as [number,number,number,number]})],carryChanges:[{at:0,node:'load',pose:{parent:'ground',slot:null,pos:pose.p.map(x=>x*1e6) as [number,number,number],rot:pose.q.map(x=>x*Q) as [number,number,number,number]}},{at:0,node:'crew',members:members.slice(0,2)},{at:c.a,node:'crew',grips:sample(c.ys[0])},{at:c.b,node:'crew',grips:sample(c.ys[1])}]});
 const f=carryPageAt(c.at,byBody,parts)!;assert.deepEqual(f.errors,[]);const body=f.bodies['draw-body0'],y=c.ys[0]+(c.ys[1]-c.ys[0])*(c.at-c.a)/(c.b-c.a),expected=[[c.x,y,0],[c.x,y+200000,0]] as [[number,number,number],[number,number,number]];
 for(const[side,i]of[['left',0],['right',1]] as const){const want=worldPoint(pose,expected[body.order[i]]);assert(Math.hypot(...body.hands[side].map((x,k)=>x-want[k]))<1e-12);}
 assert.equal(body.phase,'souls:raise');assert.equal(body.sinceUs,0);assert.equal(body.weight,1);
});
test('settling Raise contacts remain published until the HELD endpoint, then clean held contacts stay unchanged',()=>{
 const{parts,members,byBody,grips,feed}=fixture(),raise={...grips(0,2,'souls:raise'),untilUs:2000000},held={...grips(2000000,2,'souls:held')};
 raise.holds[0]={...raise.holds[0],grip:'point:grip_high',handsUm:[[0,1550000,0],[0,1750000,0]]};raise.holds[1]={...raise.holds[1],grip:'point:foot'};
 held.holds[0]={...held.holds[0],grip:'point:grip_high',handsUm:[[0,1050000,0],[0,1350000,0]]};held.holds[1]={...held.holds[1],grip:'point:foot'};
 feed({to:3000000,carryChanges:[{at:0,node:'crew',members:members.slice(0,2)},{at:0,node:'crew',grips:{...raise,untilUs:undefined}},{at:1000000,node:'crew',grips:raise},{at:2000000,node:'crew',grips:held}]});
 for(const at of[1000000,1500000,1999999,2000000,2500000]){const f=carryPageAt(at,byBody,parts)!;assert.deepEqual(f.errors,[]);const g=at<2000000?raise:held,b=f.bodies['draw-body0'];assert.equal(b.phase,g.phase);assert.equal(b.weight,1);assert.deepEqual([b.hands.left,b.hands.right],b.order.map(i=>worldPoint(f.observations[0].pose!,g.holds[0].handsUm[i])));}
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

// Self-contained controls for the listed current-sample left/right drawing stand-in.
function lateContact(at=1000000,rot=I,pair:CarryGrips['holds'][number]['handsUm']=[[0,0,-100000],[0,0,100000]]){
 const parts=new CarriedParts({apply:()=>{}}),byBody=new Map([['person','draw-person']]),m=member('person');
 const g:CarryGrips={crew:'team',load:'object',phase:'souls:held',sinceUs:0,holds:[{body:'person',grip:'point:handle',gripUm:[0,0,0],handsUm:pair}]};
 const snapshot=()=>({t:'snapshot' as const,s:{nodes:[n('floor',null),n('person','floor',{at,rot,soul:m.soul}),n('object','floor',{at}),n('team','floor',{at,crewMembers:[m],carryGrips:g})],removed:[]}});
 parts.receive(snapshot());
 const feed=(p:Partial<PartRec>)=>parts.receive({t:'part',p:{number:1,from:at,to:at,nodes:[],removed:[],samples:[],hash:true,...p}});
 const page=(time:number)=>carryPageAt(time,byBody,parts)!;
 return{parts,byBody,g,m,feed,page,snapshot};
}
test('current cosmetic contacts: late snapshot draws exactly both published points with explicit current provenance',()=>{
 const{parts,g,page}=lateContact(),f=page(1000000),b=f.bodies['draw-person'];
 assert.equal(parts.recorded.anatomical(g,'person'),null);assert.deepEqual(f.errors,[]);assert(b);
 assert.deepEqual(b.assignment,{source:'current-sample-cosmetic',chosenAt:1000000});
 assert.deepEqual([b.hands.left,b.hands.right],b.order.map(i=>worldPoint(f.observations[0].pose!,g.holds[0].handsUm[i])));
 assert.equal(parts.recorded.anatomical(g,'person'),null,'cosmetic selection never claims original boundary recovery');
});
test('current cosmetic contacts: complete ancestry keeps the historical drawing choice',()=>{
 const{parts,byBody,grips,feed,members}=fixture();feed({carryChanges:[{at:0,node:'crew',members},{at:0,node:'crew',grips:grips(0)}]});
 const b=carryPageAt(500000,byBody,parts)!.bodies['draw-body0'];assert.deepEqual(b.order,[0,1]);assert.deepEqual(b.assignment,{source:'historical-boundary',chosenAt:0});
});
test('current cosmetic contacts: turning, sliding and continuous phases keep the chosen bijection',()=>{
 const{g,feed,page}=lateContact();assert.deepEqual(page(1000000).bodies['draw-person'].order,[0,1]);
 const slid={...g,holds:[{...g.holds[0],handsUm:[[0,1000000,-100000],[0,1000000,100000]] as [[number,number,number],[number,number,number]]}]};
 feed({from:1000000,to:2000000,samples:[['person','floor',null,2000000,0,0,0,[0,0,Q,0]]],carryChanges:[{at:2000000,node:'team',grips:slid}]});
 feed({from:2000000,to:3000000,carryChanges:[{at:3000000,node:'team',grips:{...slid,phase:'souls:carry',sinceUs:3000000}}]});
 for(const time of[2000000,3000000,2000000]){const b=page(time).bodies['draw-person'];assert.deepEqual(b.order,[0,1]);assert.deepEqual(b.assignment,{source:'current-sample-cosmetic',chosenAt:1000000});assert.equal(b.hands.left[1],1);}
});
test('current cosmetic contacts: a later selection is unavailable to an earlier depicted query',()=>{
 const{page}=lateContact();assert(page(1500000).bodies['draw-person']);assert(!page(1250000).bodies['draw-person']);assert(page(1250000).errors.includes('carrier-frame:person'));
});
test('current cosmetic contacts: snapshot reset and same-time release/reacquisition invalidate old choices',()=>{
 const a=lateContact();a.page(1000000);a.parts.receive(lateContact(2000000,[0,0,Q,0]).snapshot());
 const reset=a.page(2000000).bodies['draw-person'];assert.deepEqual(reset.order,[1,0]);assert.deepEqual(reset.assignment,{source:'current-sample-cosmetic',chosenAt:2000000});
 const b=lateContact();b.page(1000000);b.feed({from:1000000,to:2000000,carryChanges:[{at:2000000,node:'team',grips:{...b.g,phase:'souls:released',sinceUs:2000000}},{at:2000000,node:'team',grips:{...b.g,sinceUs:2000000}}]});
 assert.equal(b.page(2000000).bodies['draw-person'].assignment.chosenAt,2000000);
});
test('current cosmetic contacts: missing membership, removal/recreation and expiry cannot inherit the choice',()=>{
 for(const kind of['membership','removal','expiry','gap']){
  const a=lateContact();a.page(1000000);
  if(kind==='membership'){a.feed({from:1500000,to:1500000,carryChanges:[{at:1500000,node:'team',members:[]}]});assert(!a.page(1500000).bodies['draw-person']);a.feed({from:2000000,to:2000000,carryChanges:[{at:2000000,node:'team',members:[a.m]}]});}
  if(kind==='removal'){a.feed({from:1500000,to:1500000,removed:['person']});assert(!a.page(1500000).bodies['draw-person']);a.feed({from:2000000,to:2000000,nodes:[n('person','floor',{at:2000000,soul:a.m.soul})]});}
  if(kind==='expiry'){a.feed({from:1000000,to:1000000,carryChanges:[{at:1000000,node:'team',grips:{...a.g,untilUs:1500000}}]});assert(!a.page(1500000).bodies['draw-person']);a.feed({from:2000000,to:2000000,carryChanges:[{at:2000000,node:'team',grips:{...a.g,sinceUs:0}}]});}
  if(kind==='gap')a.feed({from:2000000,to:2000000});
  const b=a.page(2000000).bodies['draw-person'];assert(b,kind);assert.equal(b.assignment.chosenAt,2000000,kind+' invalidates the old cosmetic assignment');
 }
});
test('current cosmetic contacts: a known missing interval rejects interior queries before valid coverage resumes',()=>{
 const a=lateContact();a.page(1000000);a.feed({from:2000000,to:2000000});
 for(const time of[1000001,1500000,1999999]){const f=a.page(time);assert(!f.bodies['draw-person'],'unknown interval at '+time);assert(f.errors.includes('carrier-frame:person'));}
 assert.equal(a.page(2000000).bodies['draw-person'].assignment.chosenAt,2000000);
});
test('current cosmetic contacts: future recreation cannot change a previously selected earlier drawing',()=>{
 const a=lateContact();assert.deepEqual(a.page(1000000).bodies['draw-person'].order,[0,1]);
 a.feed({from:1000000,to:2000000,samples:[['person','floor',null,2000000,0,0,0,[0,0,Q,0]]]});
 const before=a.page(2000000).bodies['draw-person'];assert.deepEqual(before.order,[0,1]);
 a.feed({from:3000000,to:3000000,removed:['person']});
 a.feed({from:4000000,to:4000000,nodes:[n('person','floor',{at:4000000,rot:[0,0,Q,0],soul:a.m.soul})]});
 assert.deepEqual(a.page(4000000).bodies['draw-person'].order,[1,0]);
 const earlier=a.page(2000000).bodies['draw-person'];assert.deepEqual(earlier.order,before.order);assert.deepEqual(earlier.assignment,before.assignment);
});
test('current cosmetic contacts: recreation after removed state expires cannot recover an old cosmetic choice',()=>{
 const a=lateContact();assert.deepEqual(a.page(1000000).bodies['draw-person'].order,[0,1]);
 a.feed({from:1000000,to:2000000,removed:['person']});a.feed({from:2000000,to:34000000});
 a.feed({from:34000000,to:35000000,nodes:[n('person','floor',{at:34000000,rot:[0,0,Q,0],soul:a.m.soul})]});
 const b=a.page(35000000).bodies['draw-person'];assert.deepEqual(b.order,[1,0]);assert.deepEqual(b.assignment,{source:'current-sample-cosmetic',chosenAt:35000000});
});
test('current cosmetic contacts: source handoff discards cosmetic choices',()=>{
 const a=lateContact();a.page(1000000);setCarryPage(a.parts);setCarryPage(null);assert.equal(a.page(2000000).bodies['draw-person'].assignment.chosenAt,2000000);
});
test('current cosmetic contacts: changed load/grip and explicit unknown contact fields cannot inherit choices',()=>{
 for(const change of['grip','load','field']){const a=lateContact();a.page(1000000);
  if(change==='field'){a.feed({from:1000000,to:2000000,nodes:[n('team','floor',{at:2000000,crewMembers:[a.m],carryField:'absent'})]});assert(!a.page(2000000).bodies['draw-person']);continue;}
  const g={...a.g,...(change==='load'?{load:'other'}:{}),holds:[{...a.g.holds[0],...(change==='grip'?{grip:'point:other'}:{})}]};
  a.feed({from:1000000,to:2000000,nodes:change==='load'?[n('other','floor',{at:2000000})]:[],carryChanges:[{at:2000000,node:'team',grips:g}]});
  assert.equal(a.page(2000000).bodies['draw-person'].assignment.chosenAt,2000000);
 }
});
test('current cosmetic contacts: incomplete current facts and future contacts fail closed',()=>{
 for(const missing of['body','load','pair','time','future']){
  const a=lateContact();
  if(missing==='body')a.feed({removed:['person']});if(missing==='load')a.feed({removed:['object']});
  if(missing==='pair')a.g.holds[0].handsUm=[[0,0,0]] as unknown as CarryGrips['holds'][number]['handsUm'];
  if(missing==='future'){a.parts.receive({...a.snapshot(),s:{...a.snapshot().s,nodes:a.snapshot().s.nodes.map(x=>x.id==='team'?{...x,carryGrips:{...a.g,sinceUs:2000000}}:x)}});}
  const f=a.page(missing==='time'?NaN:1000000);assert(!f.bodies['draw-person'],missing);assert(f.errors.length||missing==='future',missing);
 }
});
for(const pair of[[[0,0,0],[0,200000,0]],[[0,0,0],[0,0,0]]] as CarryGrips['holds'][number]['handsUm'][])test('current cosmetic contacts: generic vertical or tied pair has a deterministic bijection '+JSON.stringify(pair),()=>{
 const a=lateContact(1000000,I,pair),b=a.page(1000000).bodies['draw-person'];assert.deepEqual(b.order,[0,1]);assert.deepEqual([b.hands.left,b.hands.right],pair.map(p=>worldPoint(a.parts.recorded.pose('object',1000000)!,p)));
});

// Opt-in recording control: baseline, Parts and catch-up pointer bytes stay unchanged in the real worker.
// The sequential positive deliberately controls pointer progression and removes the later quiet watermark.
// No recording is committed; invoke with CARRY_CATCHUP_HARNESS and --test-name-pattern='catch-up discriminator'.
if(process.env.CARRY_CATCHUP_HARNESS){
 const {replay,retainedBody:body}=await import(process.env.CARRY_CATCHUP_HARNESS);
 const {V2Bridge}=await import('./bridge.ts');
 const {RecordedCarry}=await import('./recorded-carry.ts');
 const at=1796396179835541;
 type ControlMessage={t:'part';p:PartRec}|{t:'snapshot';s:SnapshotRec}|{t:'pointer';p:Pointer}|{t:'catching';behind:number}|{t:'error';message:string}|{t:'format';format:number};
 const arms=new Map<string,{parts:CarriedParts;byBody:ReadonlyMap<string,string>;messages:ControlMessage[]}>();
 for(const name of ['sequential','catchup']){
  const {messages}:{messages:ControlMessage[]}=await replay(name);const bridge=new V2Bridge({rulesVersion:'control/1'}),parts=new CarriedParts({apply:()=>{}});
  for(const m of messages){bridge.receive(m);parts.receive(m);}
  assert.equal(bridge.view.error,null);arms.set(name,{parts,byBody:bridge.nativeBodies,messages});
 }
 const held=(parts:CarriedParts)=>parts.recorded.observations(at).find(o=>o.grips.holds.some(h=>h.body===body))!.grips;
 test('catch-up discriminator: complete sequential boundary retains the anatomical assignment and carrier frame',()=>{
  const {parts,byBody,messages}=arms.get('sequential')!;
  assert.deepEqual(messages.filter(m=>m.t==='part').map(m=>m.p.number),Array.from({length:222},(_,i)=>i));
  assert(byBody.has(body));assert.deepEqual(parts.recorded.anatomical(held(parts),body),[0,1]);
  assert.deepEqual(carryPageAt(at,byBody,parts)!.errors,[]);
 });
 test('catch-up discriminator: missing mapping is independently observable with complete assignment ancestry',()=>{
  const {parts,byBody}=arms.get('sequential')!,missing=new Map(byBody);missing.delete(body);
  assert.deepEqual(parts.recorded.anatomical(held(parts),body),[0,1]);assert(!missing.has(body));
  assert(carryPageAt(at,missing,parts)!.errors.includes('carrier-frame:'+body));
 });
 test('catch-up discriminator: minimal retained snapshot cannot lend its later body pose to the assignment boundary',()=>{
  const snapshot=arms.get('catchup')!.messages.filter(m=>m.t==='snapshot').at(-1)!.s;
  const byId=new Map<string,NodeRec>(snapshot.nodes.map((n:NodeRec)=>[n.id,n])),crew=snapshot.nodes.find((n:NodeRec)=>n.carryGrips?.holds.some(h=>h.body===body)) as NodeRec,g=crew.carryGrips!;
  assert.equal(g.sinceUs,1796396081400000);assert.equal(byId.get(body)!.at,1796396088450000);assert(byId.get(body)!.at!>g.sinceUs);
  // Keep original node records, including every ancestor required by this body/load/crew. Never redate a pose.
  const ids=new Set<string>();
  const keep=(id:string)=>{if(ids.has(id))return;const n=byId.get(id);assert(n,'complete retained ancestor '+id);ids.add(id);if(n.parent!==null)keep(n.parent);};
  for(const id of [body,g.load,g.crew])keep(id);
  const r=new RecordedCarry();r.receive({t:'snapshot',s:{nodes:snapshot.nodes.filter((n:NodeRec)=>ids.has(n.id)),removed:[]}});
  assert(r.pose(body,byId.get(body)!.at!));assert.equal(r.pose(body,g.sinceUs),null);assert.equal(r.anatomical(g,body),null);
 });
 test('catch-up discriminator: actual pointer catch-up retains native body mapping through Part 221',()=>{
  const {byBody,messages}=arms.get('catchup')!;
  assert.equal(messages.filter(m=>m.t==='snapshot').length,2);
  assert.deepEqual(messages.filter(m=>m.t==='part').map(m=>m.p.number),Array.from({length:44},(_,i)=>i+178));
  assert(byBody.has(body));
 });
 test('catch-up discriminator: actual pointer catch-up must retain the original anatomical assignment',()=>{
  const {parts}=arms.get('catchup')!;assert.deepEqual(parts.recorded.anatomical(held(parts),body),[0,1]);
 });
 test('catch-up discriminator: current contacts remain published points with truthful cosmetic provenance',()=>{
  const {parts,byBody}=arms.get('catchup')!,f=carryPageAt(at,byBody,parts)!,b=f.bodies[byBody.get(body)!],g=held(parts),h=g.holds.find(h=>h.body===body)!;
  assert.deepEqual(f.errors,[]);assert.deepEqual(b.assignment,{source:'current-sample-cosmetic',chosenAt:at});
  assert.deepEqual([b.hands.left,b.hands.right],b.order.map(i=>worldPoint(parts.recorded.pose(g.load,at)!,h.handsUm[i])));
  assert.equal(parts.recorded.anatomical(g,body),null,'the stricter historical diagnostic remains unresolved');
 });
 test('catch-up discriminator: actual pointer catch-up must provide a carrier frame at the retained failed clock',()=>{
  const {parts,byBody}=arms.get('catchup')!;assert(!carryPageAt(at,byBody,parts)!.errors.includes('carrier-frame:'+body));
 });
}

test('a world that publishes no contacts draws as it does today: no carried hands, no errors, each body facing its travel',()=>{const{parts,byBody,feed}=fixture(),h=Math.SQRT1_2*Q,turned:[number,number,number,number]=[h,0,h,0];
 // an older world, or one with no carry: bodies move and the crew's load is there, but no members, holds or contacts are said
 feed({to:4000000,samples:[['body0','ground',null,0,0,0,0,I],['body0','ground',null,2000000,2000000,0,0,turned]]});
 for(const at of [0,1000000,3000000]){const f=carryPageAt(at,byBody,parts)!;assert.deepEqual(f.errors,[]);assert.deepEqual(f.bodies,{},'no hands are placed');assert.deepEqual(f.observations,[]);assert.deepEqual(f.preparations,[]);}
 assert.equal(carryHeadingAt('draw-body0',1000000,byBody,parts),null,'no hold: the world turns no one');
 const body={entity:'draw-body0',soul:'s',name:'A',heading:0,samples:[0,1,2,3].map(k=>({at:k*1e6,p:[k*1000,0,0] as [number,number,number]}))},tick=(us:number)=>Math.round(us/TICK_US),frame={rulesVersion:'test/1',datetime:'2026-06-01T12:00:00.000Z'};
 const yawAt=(us:number)=>sampleTake(chunkOf([body],tick(us),frame).take as unknown as Take,0).entities['draw-body0'].yaw;
 const before=yawAt(1000000);setNativeBodyEntities(byBody);setCarryPage(parts);
 try{assert.equal(yawAt(1000000),before,'the feed set changes nothing');assert(Math.abs(before)<.002,'its travel');}finally{setCarryPage(null);setNativeBodyEntities(new Map());}
});
