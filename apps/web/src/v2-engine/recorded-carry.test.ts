import test from 'node:test';
import assert from 'node:assert/strict';
import {RecordedCarry,worldPoint,type NativePose} from './recorded-carry.ts';
import type {NodeRec,PartRec,SampleRec} from './source/source.ts';
const Q=2**30,I:[number,number,number,number]=[Q,0,0,0];
const node=(id:string,parent:string|null,pos:NodeRec['pos']=[0,0,0],extra:Partial<NodeRec>={}):NodeRec=>({id,parent,pos,kind:'test:part',rot:I,slot:null,at:null,...extra});
const q=(y:number):[number,number,number,number]=>[Math.cos(y/2)*Q,0,Math.sin(y/2)*Q,0];
const tick=(id:string,at:number,x:number,rot=I,frame='ground',slot:number|null=null):SampleRec=>[id,frame,slot,at,x,0,0,rot];
const part=(extra:Partial<PartRec>):{t:'part';p:PartRec}=>({t:'part',p:{number:1,from:0,to:1000000,nodes:[],removed:[],samples:[],hash:true,...extra}});
const base=()=>{const r=new RecordedCarry();r.receive({t:'snapshot',s:{nodes:[node('ground',null),node('crew','ground',[0,0,0],{slots:[[1,0,0,0]]}),node('load','ground')],removed:[]}});return r;};
const near=(a:number[],b:number[],eps=1e-8)=>assert(Math.hypot(...a.map((x,i)=>x-b[i]))<=eps,`${a} != ${b}`);
test('full native quaternion pivots an endpoint while the load root stays stationary',()=>{const r=base();r.receive(part({samples:[tick('load',0,0),tick('load',1000000,0,q(Math.PI))]}));const p=r.pose('load',500000)!;near(p.p,[0,0,0]);near(worldPoint(p,[3000000,0,0]),[0,0,-3]);});
test('complete parent and slot transforms compose full native orientation; unknown frames and slots fail',()=>{const r=base();r.receive(part({nodes:[node('parent','ground',[1000000,0,0],{rot:q(Math.PI/2),slots:[[2,0,0,1000,90000]]}),node('load','parent',[1000000,0,0],{slot:2})]}));near(r.pose('load',1000000)!.p,[2,0,-1]);r.receive(part({nodes:[node('load','absent')]}));assert.equal(r.pose('load',1000000),null);r.receive(part({nodes:[node('load','parent',[0,0,0],{slot:8})]}));assert.equal(r.pose('load',1000000),null);});
test('a resting tall part keeps its static native roll before its first lift sample',()=>{const r=base(),roll:[number,number,number,number]=[Math.SQRT1_2*Q,0,0,-Math.SQRT1_2*Q];r.receive(part({from:0,to:0,nodes:[node('load','ground',[0,0,0],{rot:roll})]}));near(worldPoint(r.pose('load',0)!,[0,3000000,0]),[3,0,0]);});
test('mid-part transfer uses exact native time and never interpolates across frames',()=>{const r=base();r.receive(part({nodes:[node('load','crew')],samples:[tick('crew',0,10000000),tick('crew',1000000,11000000)],carryChanges:[{at:250000,node:'load',pose:{parent:'crew',slot:1,pos:[0,0,0],rot:I}}]}));near(r.pose('load',249999)!.p,[0,0,0]);near(r.pose('load',250000)!.p,[10.25,0,0]);r.receive(part({from:1000000,to:2000000,nodes:[node('load','ground',[12000000,0,0])],carryChanges:[{at:1250000,node:'load',pose:{parent:'ground',slot:null,pos:[12000000,0,0],rot:I}}]}));near(r.pose('load',1249999)!.p,[11,0,0]);near(r.pose('load',1250000)!.p,[12,0,0]);});
test('crew membership is independently timestamped; a later leave does not leak into an earlier draw',()=>{const r=base(),a={role:'front',body:'a',soul:'s1',link:'l1',intent:'i1'},b={...a,role:'back',body:'b'};r.receive(part({nodes:[node('crew','ground',[0,0,0],{crewMembers:[a],carryGrips:{crew:'crew',load:'load',phase:'souls:carry',sinceUs:0,holds:[]}})],carryChanges:[{at:0,node:'crew',grips:{crew:'crew',load:'load',phase:'souls:carry',sinceUs:0,holds:[]}},{at:0,node:'crew',members:[a,b]},{at:600000,node:'crew',members:[a]}]}));assert.deepEqual(r.observations(500000)[0].members?.map(m=>m.body),['a','b']);assert.deepEqual(r.observations(700000)[0].members?.map(m=>m.body),['a']);});
test('an activity metadata update never restores its old static pose over ongoing native motion',()=>{const r=base();r.receive(part({samples:[tick('crew',0,0),tick('crew',1000000,1000000)]}));r.receive(part({from:500000,to:750000,nodes:[node('crew','ground',[0,0,0],{slots:[[1,0,0,0]],crewMembers:[]})]}));near(r.pose('crew',800000)!.p,[.8,0,0]);});
test('anatomical assignment survives an unaffected leave but starts anew after release and relift, independent of seeks',()=>{
 const r=base(),holds=[{body:'a',grip:'point:front',gripUm:[0,0,0]as[number,number,number],handsUm:[[0,0,-200000],[0,0,200000]]as[[number,number,number],[number,number,number]]}];
 const g=(sinceUs:number,phase='souls:carry')=>({crew:'crew',load:'load',phase,sinceUs,holds});
 r.receive(part({nodes:[node('a','ground')],samples:[tick('a',0,0),tick('a',1000000,0,q(Math.PI))],carryChanges:[{at:0,node:'crew',grips:g(0)},{at:250000,node:'crew',grips:g(250000)},{at:500000,node:'crew',grips:g(500000,'souls:released')},{at:1000000,node:'crew',grips:g(1000000)}]}));
 const order=(t:number)=>{const g=r.observations(t)[0].grips;return r.anatomical(g,'a');};
 assert.deepEqual(order(1000000),[1,0]);assert.deepEqual(order(250000),[0,1]);assert.deepEqual(order(0),[0,1]);assert.deepEqual(order(1000000),[1,0]);
});
test('a new snapshot drops stale samples, carry phases and parents from the prior recording',()=>{const r=base();r.receive(part({samples:[tick('load',0,0),tick('load',1000000,5000000)],carryChanges:[{at:0,node:'crew',grips:{crew:'crew',load:'load',phase:'souls:carry',sinceUs:0,holds:[]}}]}));r.receive({t:'snapshot',s:{nodes:[node('ground',null),node('load','ground',[2000000,0,0])],removed:[]}});near(r.pose('load',1000000)!.p,[2,0,0]);assert.deepEqual(r.observations(1000000),[]);assert.equal(r.nodes.has('crew'),false);});
test('live trimming retains the immutable anatomical assignment, while unsupported old live clocks fail',()=>{const r=base(),holds=[{body:'a',grip:'point:front',gripUm:[0,0,0]as[number,number,number],handsUm:[[0,0,-200000],[0,0,200000]]as[[number,number,number],[number,number,number]]}],g={crew:'crew',load:'load',phase:'souls:carry',sinceUs:0,holds};r.receive(part({nodes:[node('a','ground')],carryChanges:[{at:0,node:'crew',grips:g}]}));assert.deepEqual(r.anatomical(g,'a'),[0,1]);r.receive(part({from:44000000,to:45000000,samples:[tick('a',44000000,0,q(Math.PI)),tick('a',45000000,0,q(Math.PI))]}));assert.equal(r.pose('a',1000000),null);assert.deepEqual(r.anatomical(r.observations(45000000)[0].grips,'a'),[0,1]);});
test('a final node record cannot reset motion occurring after a mid-part transfer',()=>{const r=base();r.receive(part({nodes:[node('load','ground',[1000000,0,0])],samples:[tick('load',250000,1000000),tick('load',1000000,3000000)],carryChanges:[{at:250000,node:'load',pose:{parent:'ground',slot:null,pos:[1000000,0,0],rot:I}}]}));near(r.pose('load',750000)!.p,[7/3,0,0]);near(r.pose('load',1000000)!.p,[3,0,0]);});
test('same-timestamp native release and relift remain ordered rather than collapsing into one assignment',()=>{const r=base(),holds=[{body:'a',grip:'point:front',gripUm:[0,0,0]as[number,number,number],handsUm:[[0,0,-200000],[0,0,200000]]as[[number,number,number],[number,number,number]]}],g=(sinceUs:number,phase='souls:carry')=>({crew:'crew',load:'load',phase,sinceUs,holds});r.receive(part({nodes:[node('a','ground')],samples:[tick('a',0,0),tick('a',1000000,0,q(Math.PI))],carryChanges:[{at:0,node:'crew',grips:g(0)},{at:1000000,node:'crew',grips:g(1000000,'souls:released')},{at:1000000,node:'crew',grips:g(1000000)}]}));assert.deepEqual(r.phaseHistory('crew',1000000).map(g=>g.phase),['souls:carry','souls:released','souls:carry']);assert.deepEqual(r.anatomical(r.observations(1000000)[0].grips,'a'),[1,0]);});

 test('a vertical pair uses a deterministic boundary tie-break, unchanged by later body facing',()=>{const r=new RecordedCarry();const body=node('body','ground'),load=node('load','ground'),crew=node('crew','ground');r.receive({t:'snapshot',s:{nodes:[node('ground',null),body,load,crew],removed:[]}});const g:import('./source/carry-record.ts').CarryGrips={crew:'crew',load:'load',phase:'souls:carry',sinceUs:0,holds:[{body:'body',grip:'point:vertical',gripUm:[0,0,0],handsUm:[[0,0,0],[0,200000,0]]}]};r.receive({t:'part',p:{number:1,from:0,to:1,nodes:[],removed:[],samples:[],hash:true,carryChanges:[{at:0,node:'crew',grips:g}]}});assert.deepEqual(r.anatomical(g,'body'),[0,1]);r.receive(part({samples:[tick('body',1,0,q(Math.PI))]}));assert.deepEqual(r.anatomical(g,'body'),[0,1]);});

test('depicted-time identity and parent slot replacements survive later removal without resetting motion',()=>{
 const r=base();r.receive(part({from:0,to:0,nodes:[node('crew','ground',[0,0,0],{slots:[[1,0,0,0]]}),node('load','crew',[0,0,0],{slot:1,origin:'early'})],samples:[tick('crew',0,0),tick('crew',1000000,1000000)]}));
 r.receive(part({from:500000,to:500000,nodes:[node('crew','ground',[0,0,0],{slots:[[1,1000,0,0]]}),node('load','crew',[0,0,0],{slot:1,origin:'later'})]}));
 assert.equal(r.nodeAt('load',250000)?.origin,'early');assert.equal(r.nodeAt('load',750000)?.origin,'later');
 assert.deepEqual(r.pose('load',250000)?.p,[.25,0,0]);assert.deepEqual(r.pose('load',750000)?.p,[1.75,0,0]);
 r.receive(part({from:2000000,to:2000000,removed:['load']}));assert.equal(r.nodes.has('load'),false);assert.equal(r.nodeAt('load',250000)?.origin,'early');assert.equal(r.nodeAt('load',2500000),null);assert([...r.nodesAt(750000)].some(n=>n.id==='load'));
});

test('public CBOR bigint fields survive identical and changed node metadata without truncation',async()=>{const{encode,decode}=await import('cborg'),{fieldsOf}=await import('./source/kinds-state.ts');const exact=1n<<60n,fields=fieldsOf(decode(encode(new Map([[64,exact]])),{useMaps:true}));assert.equal(typeof fields![64],'bigint');const r=base();r.receive(part({from:0,to:0,nodes:[node('load','ground',[0,0,0],{fields})]}));r.receive(part({from:1,to:1,nodes:[node('load','ground',[0,0,0],{fields:{...fields!}})]}));r.receive(part({from:2,to:2,nodes:[node('load','ground',[0,0,0],{fields:{64:exact+1n},slots:[[1,1000,0,0]]})]}));assert.equal(r.nodeAt('load',1)?.fields?.[64],exact);assert.equal(r.nodeAt('load',2)?.fields?.[64],exact+1n);assert.deepEqual(r.nodeAt('load',2)?.slots,[[1,1000,0,0]]);});


const sliding=(sinceUs=0,phase='souls:raise',body='a',grip='point:front',z=0):import('./source/carry-record.ts').CarryGrips=>({crew:'crew',load:'load',sinceUs,phase,holds:[{body,grip,gripUm:[0,0,0],handsUm:[[0,0,z-100000],[0,0,z+100000]]}]});
test('contact samples interpolate only within the same assignment, phase and onset; no extrapolation',()=>{
 for(const boundary of[sliding(1),sliding(0,'souls:held'),sliding(0,'souls:raise','b'),sliding(0,'souls:raise','a','point:other'),{...sliding(),load:'other'},{...sliding(),holds:[{...sliding().holds[0],gripUm:[1,0,0]as[number,number,number]}]}]){
  const r=base(),first=sliding(),last=sliding(0,'souls:raise','a','point:front',1000000);r.receive(part({carryChanges:[{at:0,node:'crew',grips:first},{at:1000000,node:'crew',grips:last},{at:2000000,node:'crew',grips:boundary}]}));
  assert.deepEqual(r.observations(-1),[]);assert.equal(r.observations(500000)[0].grips.holds[0].handsUm[0][2],400000);assert.equal(r.contactStates(500000)[0].grips?.holds[0].handsUm[0][2],400000);
  assert.deepEqual(r.observations(1500000)[0].grips,last);assert.deepEqual(r.observations(2500000)[0].grips,boundary);
 }
});
test('same-time contact endpoints retain incoming interpolation and outgoing selection without crossing release',()=>{
 const r=base(),first=sliding(),end=sliding(0,'souls:raise','a','point:front',1000000),release={...end,phase:'souls:released',sinceUs:1000000},restart=sliding(1000000,'souls:raise','a','point:front',3000000);
 r.receive(part({carryChanges:[{at:0,node:'crew',grips:first},{at:1000000,node:'crew',grips:end},{at:1000000,node:'crew',grips:release},{at:1000000,node:'crew',grips:restart}]}));
 assert.equal(r.observations(500000)[0].grips.holds[0].handsUm[0][2],400000);assert.deepEqual(r.observations(1000000)[0].grips,restart);assert.equal(r.phaseHistory('crew',1000000).length,4);
});
test('sliding contacts retain anatomical assignment through body turns, random seeks and a snapshot reset',()=>{
 const r=base(),first=sliding(),last=sliding(0,'souls:raise','a','point:front',1000000);r.receive(part({nodes:[node('a','ground')],samples:[tick('a',0,0),tick('a',1000000,0,q(Math.PI))],carryChanges:[{at:0,node:'crew',grips:first},{at:1000000,node:'crew',grips:last}]}));
 for(const time of[1000000,750000,250000,1000000])assert.deepEqual(r.anatomical(r.observations(time)[0].grips,'a'),[0,1]);
 r.receive({t:'snapshot',s:{nodes:[node('ground',null),node('crew','ground'),node('load','ground')],removed:[]}});assert.deepEqual(r.observations(500000),[]);
});

test('identical same-time endpoints separated by release are not deduplicated away',()=>{
 const r=base(),g=sliding(1000000);r.receive(part({carryChanges:[{at:1000000,node:'crew',grips:g},{at:1000000,node:'crew',grips:{...g,phase:'souls:released'}},{at:1000000,node:'crew',grips:{...g}}]}));assert.deepEqual(r.phaseHistory('crew',1000000).map(g=>g.phase),['souls:raise','souls:released','souls:raise']);assert.equal(r.observations(1000000)[0].grips.phase,'souls:raise');
});
test('sliding into a new phase retains an uninterrupted anatomical assignment and does not prepare a new hold',()=>{
 const r=base(),first=sliding(),next=sliding(1000000,'souls:held','a','point:front',1000000);r.receive(part({nodes:[node('a','ground')],samples:[tick('a',0,0),tick('a',1000000,0,q(Math.PI))],carryChanges:[{at:0,node:'crew',grips:first},{at:1000000,node:'crew',grips:next}]}));assert.deepEqual(r.anatomical(next,'a'),[0,1]);assert.deepEqual(r.preparing(900000),[]);
});

test('part as-at contacts begin at their actual boundary, not an earlier phase onset',()=>{
 const r=base(),g=sliding(0);r.receive(part({from:1000000,to:1000000,nodes:[node('a','ground'),node('crew','ground',[0,0,0],{carryGrips:g})]}));assert.deepEqual(r.observations(999999),[]);assert.deepEqual(r.observations(1000000)[0].grips,g);assert.deepEqual(r.anatomical(g,'a'),[0,1]);
});

test('a future envelope after snapshot reset cannot leak through an old phase onset or interpolate with the prior recording',()=>{
 const r=base();r.receive(part({carryChanges:[{at:0,node:'crew',grips:sliding()},{at:1000000,node:'crew',grips:sliding(0,'souls:raise','a','point:front',1000000)}]}));r.receive({t:'snapshot',s:{nodes:[node('ground',null),node('crew','ground'),node('load','ground')],removed:[]}});
 r.receive(part({from:1000000,to:2000000,carryChanges:[{at:2000000,node:'crew',grips:sliding(0,'souls:raise','a','point:front',2000000)}]}));assert.deepEqual(r.observations(1999999),[]);assert.equal(r.observations(2000000)[0].grips.holds[0].handsUm[0][2],1900000);
});
