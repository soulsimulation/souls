// #6507: never repetitive. The director's memory of shots and its hard bounds (1 and 5 here; 2 marks a return), the
// programme's bounds 2 to 4 (camera/broadcast-programme.ts, broadcast-moves.ts), on made-up scenes.
import assert from 'node:assert/strict';
import {test} from 'node:test';
import {WorldDirector,candidates,drawLandmark,placeOf,MEMORY,RETURN,MINE_RETURN,type DirectorChoice,type DirectorInput,type Landmark,type ShotRecord} from '../src/WorldDirector.ts';
import {Moves,want,CLOSE,MOVES} from '../src/camera/broadcast-moves.ts';
import {freshOpening,type Beat} from '../src/camera/broadcast-programme.ts';
import {clearlyUnlike} from '../src/camera/executor.ts';

const body=(id:string,x:number,z:number,activity='idle')=>({id,p:[x,0,z],activity});
const shot=(key:string,souls:string[],t0:number,t1:number,extra:Partial<ShotRecord>={}):ShotRecord=>({key,souls,t0,t1,scale:'M',move:'still',view:null,place:null,tier:null,...extra});
/** Two Souls equally busy far apart (a and b) and four idle ones. */
const two=(t:number,mine?:ReadonlySet<string>):DirectorInput=>({now:t,landmarks:[],speaking:new Map(),...(mine?{mine}:{}),
  bodies:[body('a',0,0,'read'),body('b',200,0,'read'),body('i1',-200,0),body('i2',0,200)]});
const first=(seed:number,records:ShotRecord[],input:DirectorInput)=>{const d=new WorldDirector(seed);for(const r of records)d.remember(r);return d.choose(input);};
const key=(c:DirectorChoice|null)=>c?.key??'none';

test('#6507 bound 1: Souls that left the screen do not return within 120 s, then may', () => {
  const left=[shot('soul:a',['a'],0,50)];
  for(let s=1;s<=40;s++){
    assert.equal(key(first(s,left,two(50+RETURN-1))),'soul:b',`seed ${s}: a returned ${RETURN-1} s after leaving`);
  }
  const after=new Set(Array.from({length:40},(_,s)=>key(first(s+1,left,two(50+RETURN+1)))));
  assert.ok(after.has('soul:a')&&after.has('soul:b'),'after 120 s both are drawn again: '+[...after]);
  const c=first(1,[shot('soul:b',['b'],0,10)],two(10+RETURN+1)) ;
  if(c?.key==='soul:b')assert.ok(c.kind==='subjects'&&c.returning,'a return after the bound is marked (bound 2 opens it afresh)');
});

test('#6507 bound 1: a development lets them back; with nothing else to show the bound is waived and says so', () => {
  const d=new WorldDirector(1);d.remember(shot('soul:a',['a'],0,50));
  d.choose(two(55));
  const ofA=(x:DirectorInput)=>candidates(x).find(c=>c.key==='soul:a')!;
  assert.equal(d.allowed(ofA(two(56)),two(56)),1,'nothing new: a return too soon');
  const changed=(t:number):DirectorInput=>({...two(t),bodies:[body('a',0,0,'paint'),...two(t).bodies.slice(1)]});
  d.choose(changed(57));
  assert.equal(d.allowed(ofA(changed(58)),changed(58)),0,'a Soul that began something new may return');
  const alone=(t:number):DirectorInput=>({now:t,landmarks:[],speaking:new Map(),bodies:[body('a',0,0,'read')]});
  const c=first(1,[shot('soul:a',['a'],0,50)],alone(60));
  assert.equal(c?.key,'soul:a');assert.equal(c?.kind==='subjects'&&c.why,'bound-1 waived');
});

test('#6883: when every candidate would come back too soon and a town view may be shown, the view is shown, not the waiver', () => {
  const L:Landmark[]=['p','q'].map((id,i)=>({id,label:id,p:[i*50,20,30],target:[i*50,1,0]}));
  // one Soul, left 5 s before the first look; with views it is not shown again within 120 s, without them it is waived
  const one=(t:number,views:Landmark[]):DirectorInput=>({now:t,landmarks:views,speaking:new Map(),bodies:[body('a',0,0,'read')]});
  for(let s=1;s<=5;s++)for(const views of [L,[]]){
    const d=new WorldDirector(s);d.remember(shot('soul:a',['a'],0,45));
    const seen=[50,55,60,65,70,75,80].map(t=>d.choose(one(t,views)));
    if(views.length)assert.ok(seen.every(c=>c?.kind==='landmark'),`seed ${s}: ${seen.map(key)}`);
    else assert.ok(seen[0]?.kind==='subjects'&&seen[0].why==='bound-1 waived',`seed ${s}, no view: the waiver (${key(seen[0])})`);
  }
});

test('#6507 A2: a story with a Soul of the viewer\'s may return after 60 s and not before; one without, after 120 s', () => {
  const mine=new Set(['a']),left=[shot('soul:a',['a'],0,50)];
  const at=(t:number,m?:ReadonlySet<string>)=>new Set(Array.from({length:40},(_,s)=>key(first(s+1,left,two(t,m)))));
  assert.ok(!at(50+MINE_RETURN-1,mine).has('soul:a'),'mine, 59 s: not yet');
  assert.ok(at(50+MINE_RETURN+1,mine).has('soul:a'),'mine, 61 s: may');
  assert.ok(!at(50+MINE_RETURN+1).has('soul:a'),'not mine, 61 s: not yet');
  assert.ok(at(50+RETURN+1).has('soul:a'),'not mine, 121 s: may');
});

test('#6507 bound 5: no third shot running in one 20 m place unless tier 1; a view is not shown again within 5 minutes while others exist', () => {
  const here=placeOf([0,0,0]),run=[shot('soul:x',['x'],0,20,{place:here}),shot('soul:y',['y'],20,40,{place:here})];
  for(let s=1;s<=20;s++)assert.equal(key(first(s,run,two(41))),'soul:b',`seed ${s}`);
  const talk=(t:number):DirectorInput=>({...two(t),speaking:new Map([['a',{thread:'t',at:t-1}],['i3',{thread:'t',at:t-2}]]),bodies:[...two(t).bodies,body('i3',1,0)]});
  const c=first(1,run,talk(41));assert.ok(c?.kind==='subjects'&&c.members.includes('a'),'tier 1 (Souls together) may stay in the place: '+key(c));
  const L:Landmark[]=['p','q','r','s'].map((id,i)=>({id,label:id,p:[i*50,20,30],target:[i*50,1,0]}));
  const views={now:0,landmarks:L,speaking:new Map(),bodies:[]} as DirectorInput;
  for(let s=0;s<50;s++){const l=drawLandmark(views,[],()=>s/50,new Set(['p','q','r']));assert.equal(l?.id,'s');}
  assert.ok(drawLandmark(views,[],()=>.1,new Set(['p','q','r','s'])),'all shown: one is drawn still');
  const d=new WorldDirector(1);d.remember(shot('view:p',[],0,10,{view:'p'}));assert.equal(d.memory.list.length,1);
  d.remember(shot('soul:a',['a'],MEMORY+20,MEMORY+30));assert.equal(d.memory.list.length,1,'the memory keeps five minutes');
});

test('#6507 bound 2: a returning choice opens on a fresh framing; bound 4: the same lead again is clearly unlike', () => {
  const beat=(lead:string,kind:Beat['kind']='soul'):Beat=>({kind,lead,wide:false,scene:null,why:'soul'});
  const a=beat('a'),a2=beat('a'),b=beat('b');
  assert.equal(freshOpening(b,a,{key:'soul:a',focus:'a',members:['a'],returning:true},'soul:b'),true,'a return opens fresh');
  assert.equal(freshOpening(b,a,{key:'soul:a',focus:'a',members:['a']},'soul:b'),false,'a first visit does not');
  assert.equal(freshOpening(a,a2,{key:'soul:a',focus:'a',members:['a']},'soul:a'),true,'the same lead again: fresh');
  assert.equal(freshOpening(a,a,{key:'soul:a',focus:'a',members:['a']},'soul:a'),false,'the beat running: nothing');
  // the measure is the executor's cut test: 30 degrees round the subject, or 1.3 times the distance
  assert.equal(clearlyUnlike([0,0,0],[10,2,0],[10*Math.cos(.6),2,10*Math.sin(.6)]),true);
  assert.equal(clearlyUnlike([0,0,0],[10,2,0],[10*Math.cos(.3),2,10*Math.sin(.3)]),false);
  assert.equal(clearlyUnlike([0,0,0],[10,2,0],[14,2,0]),true);
});

test('#6507 bound 3: after two still shots the next moves from its first frame, never as the one before, and two medium shots are followed by a closer one', () => {
  assert.deepEqual(want([{move:'still',scale:'M'},{move:'still',scale:'W'}]),{move:true,not:null,close:false});
  assert.deepEqual(want([{move:'pan',scale:'M'},{move:'still',scale:'M'}]),{move:false,not:null,close:true});
  assert.deepEqual(want([{move:'still',scale:'W'},{move:'pull-out',scale:'M'}]),{move:false,not:'pull-out',close:false});
  const pose={eye:[0,1.6,8] as [number,number,number],look:[0,1,0] as [number,number,number],fov:40,cut:true};
  const soul=[[0,0,0]] as const;
  const run=(w:ReturnType<typeof want>,kind:'soul'|'scene'='soul',souls:readonly (readonly number[])[]=soul)=>{const m=new Moves();return m.apply({t:10,pose,aspect:16/9,beat:{},kind,wide:false,souls,cue:false,want:w});};
  const moved=run({move:true,not:null,close:false});
  assert.equal(moved.move,'push-in','moves from its first frame, without a cue');
  assert.equal(run({move:true,not:'push-in',close:false}).move,null,'never the move of the shot before');
  assert.equal(run({move:false,not:null,close:false}).move,null,'nothing asked: no move without a cue');
  const close=run({move:false,not:null,close:true});
  assert.equal(close.move,'push-in');assert.ok(Math.abs(close.fov-pose.fov*CLOSE.from)<1e-9,'a close opening starts closer');
  const group=[[-1.5,0,0],[1.5,0,0]] as const;
  assert.equal(run({move:true,not:'pan',close:false},'scene',group).move,'pull-out','a scene after a pan: a pull-out');
  assert.ok(MOVES.zoom>CLOSE.to);
});

test('#6507 A3: with the memory filled as shots end, two seeds give two orders and one seed the same order twice', () => {
  const busy=(t:number):DirectorInput=>({now:t,landmarks:[],speaking:new Map(),bodies:[body('a',0,0,'read'),body('b',60,0,'dance'),body('c',120,0,'paint'),body('e',0,60,'garden'),body('f',60,60,'eat')]});
  const order=(seed:number)=>{const d=new WorldDirector(seed),out:string[]=[];let open:{key:string;souls:string[];t0:number}|null=null;
    for(let t=0;t<600;t+=.25){const c=d.choose(busy(t)),k=key(c);
      if(open?.key!==k){if(open)d.remember(shot(open.key,open.souls,open.t0,t));open={key:k,souls:c?.kind==='subjects'?[c.focus]:[],t0:t};out.push(k);}}
    return out;};
  assert.deepEqual(order(7),order(7),'one seed, the same order');
  assert.notDeepEqual(order(7),order(8),'two seeds, two orders');
  const o=order(7),last=new Map<string,number>();let i=0;
  // (no subject returns within the bound: each is shown, then the others, before it comes back)
  for(const k of o){const p=last.get(k);if(p!==undefined)assert.ok(i-p>=2,`${k} back at once: ${o.join()}`);last.set(k,i++);}
});
