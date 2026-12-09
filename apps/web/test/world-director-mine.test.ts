// #6508: Broadcast leans toward the viewer's own Souls (WorldDirector `mine`): inside the draw's band, a close on theirs,
// check-ins, a cap, and exactly the plain programme without them.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {test} from 'node:test';
import {WorldDirector,MINE_CAP,MINE_WINDOW,type DirectorChoice,type DirectorInput,type Landmark,type SubjectChoice} from '../src/WorldDirector.ts';

const L:Landmark[]=[{id:'commons',label:'Commons',p:[35,20,35],target:[8,1,0]},{id:'market',label:'Market',p:[83,12,42],target:[70,1,29]}];
const body=(id:string,x:number,z:number,activity='idle',y=0)=>({id,p:[x,y,z],activity});
type Shot={key:string;from:number;to:number;members:string[]};
/** Every choice from `from` to `to` at the director's rate (4 a second), as shots: key, start, end and members. */
const film=(d:WorldDirector,input:(t:number)=>DirectorInput,from:number,to:number)=>{
  const shots:Shot[]=[];
  for(let t=from;t<to;t+=.25){const c:DirectorChoice|null=d.choose(input(t)),key=c?.key??'none';
    if(shots.at(-1)?.key!==key)shots.push({key,from:t,to:t+.25,members:c?.kind==='subjects'?[...c.members]:[]});else shots.at(-1)!.to=t+.25;}
  return shots;
};

test('#6508 A1: two equally busy Souls far apart, one of them mine: mine is the first subject in 60 to 70% of seeds', () => {
  const six=(t:number,mine?:ReadonlySet<string>):DirectorInput=>({now:t,landmarks:[],speaking:new Map(),...(mine?{mine}:{}),
    bodies:[body('m',0,0,'read'),body('o',200,0,'read'),body('i1',-200,0),body('i2',0,200),body('i3',0,-200),body('i4',200,200)]});
  const firsts=(mine?:ReadonlySet<string>)=>{let n=0;for(let s=1;s<=1000;s++)if(new WorldDirector(s).choose(six(0,mine))?.key==='soul:m')n++;return n/1000;};
  const lean=firsts(new Set(['m'])),plain=firsts();
  assert.ok(lean>=.6&&lean<=.7,`mine first in ${(lean*100).toFixed(1)}% of seeds`);
  assert.ok(Math.abs(plain-.5)<.05,`without mine ${(plain*100).toFixed(1)}% (about even)`);
});

test('#6508 A2: my Soul idle, a conversation live elsewhere: the conversation first; check-ins within 65 s, at most 12 s, the next within 225 s', () => {
  const d=new WorldDirector(3,{cast:true}),mine=new Set(['m']);
  const scene=(t:number):DirectorInput=>({now:t,landmarks:L,mine,speaking:new Map([['a',{thread:'c',at:Math.floor(t/4)*4}],['b',{thread:'c',at:Math.floor((t+2)/4)*4}]]),
    bodies:[body('a',8,0,'sit'),body('b',9.5,0,'sit'),body('c',40,40,'walk'),body('e',-30,10),body('m',-90,-90)]});
  const shots=film(d,scene,0,600),subjects=shots.filter(s=>!s.key.startsWith('landmark:'));
  assert.equal(subjects[0].key,'conversation:c','the conversation is chosen first: '+shots.map(s=>s.key).join());
  const ins=shots.filter(s=>s.key.startsWith('mine:'));
  assert.ok(ins.length>=2,'check-ins: '+shots.map(s=>`${s.key}@${s.from}`).join());
  assert.ok(ins[0].from<=65,`first check-in at ${ins[0].from} s`);
  for(const s of ins)assert.ok(s.to-s.from<=12,`a check-in of ${s.to-s.from} s`);
  for(let i=1;i<ins.length;i++){
    assert.ok(ins[i].from-ins[i-1].from<=225,`next check-in ${ins[i].from-ins[i-1].from} s after the last`);
    assert.ok(shots.some(s=>s.from>=ins[i-1].to&&s.to<=ins[i].from&&s.key==='conversation:c'),'the programme goes on between them');
  }
});

test('#6508 A3: owning five of six Souls, the weight factor is 1.17 or less and no check-in is ever taken', () => {
  const d=new WorldDirector(5,{cast:true}),mine=new Set(['m1','m2','m3','m4','m5']);
  const scene=(t:number):DirectorInput=>({now:t,landmarks:L,mine,speaking:new Map(),
    bodies:[body('m1',0,0,'read'),body('m2',40,0),body('m3',80,0,'walk'),body('m4',0,60),body('m5',-60,-60,'dance'),body('o',100,100,'paint')]});
  const shots=film(d,scene,0,600);
  assert.ok(!shots.some(s=>s.key.startsWith('mine:')),'no check-ins: '+shots.map(s=>s.key).join());
  const lean=(d as unknown as {lean:(c:SubjectChoice)=>number}).lean;
  const factor=lean({kind:'subjects',key:'soul:m1',label:'busy',score:6,focus:'m1',members:['m1'],phase:'working',twoShot:false});
  assert.ok(factor<=1.17,`factor ${factor}`);
});

test('#6508 A4: ten minutes, my one Soul idle in a quiet corner, others busy: every 3 minutes at most 35% on mine, three check-ins or more', () => {
  for(const seed of [1,2,3,4,5]){
    const d=new WorldDirector(seed,{cast:true}),mine=new Set(['m']),on:boolean[]=[];
    const scene=(t:number):DirectorInput=>({now:t,landmarks:L,mine,speaking:new Map(),
      bodies:[body('a',0,0,'read'),body('b',30,0,'dance'),body('c',60,10,'paint'),body('e',0,40,'garden'),body('f',30,40,t%120<60?'walk':'eat'),body('m',-150,-150)]});
    let ins=0,prev='';
    for(let t=0;t<600;t+=.25){const c=d.choose(scene(t));on.push(c?.kind==='subjects'&&c.members.includes('m'));if(c?.key.startsWith('mine:')&&c.key!==prev)ins++;prev=c?.key??'';}
    const per=MINE_WINDOW*4;
    for(let i=per;i<=on.length;i++){const air=on.slice(i-per,i).filter(Boolean).length/4;assert.ok(air<=MINE_CAP*MINE_WINDOW+.5,`seed ${seed}: ${air} s of mine in the 3 minutes to ${i/4} s`);}
    assert.ok(ins>=3,`seed ${seed}: ${ins} check-ins`);
  }
});

test('#6508 the close goes to mine: a candidate with several members takes my Soul as its focus', () => {
  const d=new WorldDirector(1),c=d.choose({now:0,landmarks:[],speaking:new Map(),mine:new Set(['z']),bodies:[body('a',0,0,'read'),body('b',1,0,'read'),body('z',2,0,'read')]});
  assert.ok(c?.kind==='subjects'&&c.members.length>1&&c.focus==='z',JSON.stringify(c));
});

// A5: the choices main makes for seed 7 over 300 s of a lively scene (recorded on main 53cc240, before #6508), by
// whether the cast rules are on and whether the world has views.
const lively=(t:number,landmarks:Landmark[]):DirectorInput=>{
  const talk=t>40&&t<160,game=t>120&&t<220;
  return {now:t,landmarks,speaking:new Map(talk?[['a',{thread:'c1',at:Math.floor(t/5)*5}],['b',{thread:'c1',at:Math.floor((t+2)/5)*5}]]:[]),
    bodies:[body('a',0,0,talk?'sit':'walk'),body('b',1.5,0,'sit'),body('c',60,-10,t<200?'read':'walk'),body('d',-40,30,'dance'),body('e',-41,31,'dance'),body('f',-42,29,'stretch'),
      body('w',20+((t*1.2)%60),50,'walk'),body('g1',100,100,game?'play-frisbee':'idle'),body('g2',110,100,game?'play-frisbee':'idle'),...(t>90?[body('n',-80,-80,'walk')]:[])]};
};
const trace=(cast:boolean,landmarks:Landmark[],mine?:ReadonlySet<string>)=>{
  const d=new WorldDirector(7,{cast}),out:string[]=[];
  for(let t=0;t<300;t+=.25){const c=d.choose({...lively(t,landmarks),...(mine?{mine}:{})});const s=`${c?.key}|${c?.kind==='subjects'?c.focus:''}`;if(out.at(-1)?.split('@')[0]!==s)out.push(s+'@'+t);}
  return createHash('sha1').update(out.join(';')).digest('hex').slice(0,12);
};
test('#6508 A5: no set, an empty set and a set with no body here give exactly main\'s choices for the same seed', () => {
  const main:[boolean,Landmark[],string][]=[[false,L,'fff4363cae4f'],[false,[],'a9be19e2a59a'],[true,L,'d1840843a003'],[true,[],'1e3d137fc20b']];
  for(const [cast,l,want] of main)for(const mine of [undefined,new Set<string>(),new Set(['elsewhere'])])
    assert.equal(trace(cast,l,mine),want,`cast ${cast}, ${l.length} views, mine ${mine?`{${[...mine]}}`:'absent'}`);
  assert.notEqual(trace(true,L,new Set(['c'])),'d1840843a003','a Soul of mine here changes them');
});
