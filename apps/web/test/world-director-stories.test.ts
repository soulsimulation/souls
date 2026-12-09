import assert from 'node:assert/strict';
import {test} from 'node:test';
import {WorldDirector,MIN_CUT,FLOOR_LOW,FLOOR_HIGH,HOLD_LIMIT,type DirectorInput,type DirectorChoice,type Landmark} from '../src/WorldDirector.ts';
import {stories,type Story,type StoryActivity} from '../src/camera/broadcast-interest.ts';

// #6506: the live director's social stories (camera/broadcast-interest.ts) in the director.
const L:Landmark[]=[{id:'commons',label:'Commons',p:[35,20,35],target:[8,1,0]},{id:'market',label:'Market',p:[83,12,42],target:[70,1,29]},{id:'farm',label:'Farm',p:[-40,15,10],target:[-30,1,0]}];
const body=(id:string,x:number,z:number,activity='idle',y=0)=>({id,p:[x,y,z],activity});
type Scene=(t:number)=>{input:Omit<DirectorInput,'stories'>;activities:StoryActivity[]};
/** Runs a director over a scene every 0.25 s, the stories made as the stage makes them; each step's choice. */
function film(d:WorldDirector,scene:Scene,from:number,to:number){
  let before:Story[]|null=null;const out:{t:number;c:DirectorChoice|null}[]=[];
  for(let t=from;t<to;t+=.25){
    const {input,activities}=scene(t);
    before=stories({activities,bodies:input.bodies,speaking:input.speaking,now:t,before});
    out.push({t,c:d.choose({...input,stories:before})});
  }
  return out;
}
const keys=(xs:{c:DirectorChoice|null}[])=>xs.map(x=>x.c?.key??'none').filter((k,i,a)=>a[i-1]!==k);
const tier1=(c:DirectorChoice|null)=>c?.kind==='subjects'&&c.tier===1;

test('#6506 A1: a started activity of three walkers beats a lone dancer and a town view', () => {
  const scene:Scene=t=>({input:{bodies:[body('a',t*.8,0,'walk'),body('b',t*.8,1,'walk'),body('c',t*.8,2,'walk'),body('d',40,40,'dance')],speaking:new Map(),now:t,landmarks:L},
    activities:[{id:'carry:1',started:true,members:[{body:'a'},{body:'b'},{body:'c'}]}]});
  const shot=film(new WorldDirector(3,{cast:true,stories:true}),scene,0,20);
  assert.equal(shot[0].c?.key,'activity:carry:1','the activity, not the opening view');
  assert.deepEqual(keys(shot),['activity:carry:1']);
  const c=shot[0].c!;assert.ok(c.kind==='subjects'&&c.tier===1&&c.why==='activity started');
  assert.deepEqual(c.kind==='subjects'&&c.members,['a','b','c']);
  // (main: three walkers at 1.5 each; the town view, then the dancer)
  const before=new WorldDirector(3,{cast:true,stories:true});
  assert.equal(before.choose({...scene(0).input})?.key,'landmark:commons','without its story: the opening view');
});

test('#6506 a held story keeps its focus while its members speak in turn (the planner keeps one lead)', () => {
  const scene:Scene=t=>({input:{bodies:[body('a',0,0,'sit'),body('b',1,0,'sit'),body('c',0,1,'sit')],speaking:new Map([[['a','b','c'][Math.floor(t/3)%3],{thread:'x',at:Math.floor(t/3)*3}]]),now:t,landmarks:[]},
    activities:[{id:'table',started:true,members:[{body:'a'},{body:'b'},{body:'c'}]}]});
  const shot=film(new WorldDirector(2,{cast:true,stories:true}),scene,0,20),run=shot.slice(0,shot.findIndex(x=>x.c?.key!=='activity:table'));
  assert.ok(run.length>=24,'the story is held at least its 6 s ('+keys(shot).join()+')');
  const focus=new Set(run.map(x=>x.c?.kind==='subjects'?x.c.focus:''));
  assert.equal(focus.size,1,'one lead while a, b and c speak in turn: '+[...focus].join());
});

test('#6506 a story\'s focus is never a member walking off, even the last to speak', () => {
  // the activity starts at 10 s; c spoke last (at 9 s) and, in one run, walks round in a circle from 10 s (leaving, as far as the director can tell), within its reach
  const run=(jogs:boolean)=>{
    const scene:Scene=t=>({input:{bodies:[body('a',0,0,'idle'),body('b',1,0,'idle'),body('c',jogs&&t>=10?2*Math.cos(t-10):2,jogs&&t>=10?1+2*Math.sin(t-10):1,jogs&&t>=10?'walk':'idle')],speaking:t>=9?new Map([['c',{thread:'x',at:9}]]):new Map(),now:t,landmarks:[]},
      activities:[{id:'talk',started:t>=10,members:[{body:'a'},{body:'b'},{body:'c'}]}]});
    const c=film(new WorldDirector(4,{cast:true,stories:true}),scene,0,25).find(x=>x.c?.key==='activity:talk')?.c;
    return c?.kind==='subjects'?c.focus:null;
  };
  assert.equal(run(false),'c','the last to speak');
  assert.ok(!['c',null].includes(run(true)),'not when it is walking: '+run(true));
});

test('#6506 A2: a started activity of two sitters beats a walker; a member joining makes it fresh once, for 6 s', () => {
  // two talking at the far side score 12 (the conversation stays as it is); the story of two sitters 9.6, of three 9.9
  const speaking=(t:number)=>new Map([['x',{thread:'t1',at:Math.floor(t/5)*5}],['y',{thread:'t1',at:Math.floor(t/5)*5-2}]]);
  const sitters=(t:number):Scene=>u=>({input:{bodies:[body('s1',0,0,'sit'),body('s2',1,0,'sit'),body('s3',u>=t?1:30,u>=t?1:30,u>=t?'sit':'walk'),body('w',10+u,5,'walk')],speaking:new Map(),now:u,landmarks:L},
    activities:[{id:'table',started:true,members:(u>=t?['s1','s2','s3']:['s1','s2']).map(b=>({body:b}))}]});
  assert.equal(film(new WorldDirector(5,{cast:true,stories:true}),sitters(1e9),0,1)[0].c?.key,'activity:table','two sitters beat a walker and the town');
  const talking=(t:number):Scene=>u=>{const s=sitters(t)(u);return {...s,input:{...s.input,speaking:speaking(u),bodies:[...s.input.bodies,body('x',60,60,'idle'),body('y',61,60,'idle')]}};};
  const key=(shot:{t:number;c:DirectorChoice|null}[],t:number)=>shot.find(x=>Math.abs(x.t-t)<1e-9)!.c?.key;
  // seed 5: the table first, then the talk from 6 s; a third sits down at 15 s, 9 s into the talk's shot
  const plain=film(new WorldDirector(5,{cast:true,stories:true}),talking(1e9),0,40),joined=film(new WorldDirector(5,{cast:true,stories:true}),talking(15),0,40);
  assert.equal(key(plain,14.75),'conversation:t1');assert.equal(key(joined,14.75),'conversation:t1');
  assert.ok(plain.filter(x=>x.t>=15&&x.t<30).every(x=>x.c?.key==='conversation:t1'),'with nobody joining the talk keeps the camera');
  assert.equal(key(joined,15),'activity:table','the join makes the table fresh: it takes the camera (the talk has had 6 s)');
  const left=joined.find(x=>x.t>15&&x.c?.key!=='activity:table')!;
  assert.ok(left&&left.t<=15+24,'and it gives way in time');
  assert.ok(joined.filter(x=>x.t>left.t&&x.t<=left.t+MIN_CUT).every(x=>x.c?.key!=='activity:table'),'once: shown since, it is not fresh again');
  const s=stories({activities:talking(15)(16).activities,bodies:talking(15)(16).input.bodies,speaking:new Map(),now:16,before:null})[0];
  const later=stories({activities:talking(15)(17).activities,bodies:talking(15)(17).input.bodies,speaking:new Map(),now:17,before:[s]})[0];
  assert.equal(later.developed,-Infinity,'no development without a change');
});

test('#6506 A3: one story live for 4 minutes among other candidates: tier-1 shots have FLOOR_LOW to FLOOR_HIGH of every rolling 2 minutes (inside the issue\'s 60 to 85%)', () => {
  // (with town views, and in a world with none, where the others are only walkers and Souls standing about)
  for(const seed of [1,2,3,4,5]) for(const cast of [true,false]) for(const views of [L,[]]){
    const scene:Scene=t=>({input:{bodies:[body('s1',0,0,'sit'),body('s2',1,0,'sit'),body('s3',0,1,'sit'),...(views.length?[body('r',40,-5,'read'),body('d',-30,30,'dance'),body('p',30,40,'paint')]:[body('i',40,-5,'idle'),body('j',-30,30,'idle')]),body('w',10+t*.5,-20,'walk')],speaking:new Map(),now:t,landmarks:views},
      activities:[{id:'game',started:true,members:[{body:'s1'},{body:'s2'},{body:'s3'}]}]});
    const shot=film(new WorldDirector(seed,{cast,stories:true}),scene,0,240);
    for(let end=120;end<=240;end+=5){
      const w=shot.filter(x=>x.t>=end-120&&x.t<end),share=w.filter(x=>tier1(x.c)).length/w.length;
      // (#7069: a cut is held at least MIN_CUT, so a bound may be passed by that much of the window)
      const hold=MIN_CUT/120+1e-9;
      assert.ok(share>=FLOOR_LOW-hold&&share<=FLOOR_HIGH+hold,`seed ${seed} cast ${cast} views ${views.length}: ${(share*100).toFixed(1)}% in the 2 minutes to ${end} s: ${keys(shot).join(' ')}`);
    }
  }
});

test('#6506 A4: no stories and nobody talking, or the switch off, gives exactly main\'s choices for a fixed seed', () => {
  const main=["landmark:commons@|0","soul:g1@g1|7","landmark:farm@|31","soul:r@r|37","group:w2@w2|50","soul:g2@g2|56","landmark:market@|80","soul:g1@g1|86","landmark:farm@|110","soul:d@d|116","landmark:market@|140","soul:g1@g1|146","landmark:commons@|170","soul:r@r|180","landmark:farm@|204","soul:s2@s2|218","soul:g1@g1|226","landmark:market@|250","soul:s2@s2|264","soul:r@r|272","landmark:commons@|296"];
  const L3=L;
  const scene=(t:number):DirectorInput=>({bodies:[
    body('w1',10+Math.sin(t/20)*15,t%40,'walk'),body('w2',-20+t%30,5,'walk'),body('r',70,-5,t%90<50?'read':'idle'),
    body('s1',0,0,'sit'),body('s2',1.2,0,'sit'),body('d',30,30,t>100&&t<160?'dance':'idle'),body('sw',5,60,'swim',-1),
    body('g1',-10,-30,'wave'),body('g2',-11,-31,'clap'),body('g3',-9,-32,'idle')],speaking:new Map(),now:t,landmarks:L3});
  // (with the switch off, a live story is ignored: `?director=stories` is off by default, and then Broadcast is main's)
  const table=stories({activities:[{id:'table',started:true,members:[{body:'s1'},{body:'s2'}]}],bodies:scene(0).bodies,speaking:new Map(),now:0,before:null});
  const run=(d:WorldDirector,s?:readonly Story[])=>{const seen:string[]=[];
    for(let t=0;t<300;t+=.25){const c=d.choose({...scene(t),...(s?{stories:s}:{})});const k=(c?.key??'none')+'@'+(c?.kind==='subjects'?c.focus:'');if(seen.at(-1)?.split('|')[0]!==k)seen.push(k+'|'+t);}
    return seen;};
  for(const cast of [false,true]) for(const s of [undefined,[],table]){
    // (#6511: switch on, Souls here act (read, dance, wave, clap), so after the opening a view is only a beat: at most
    // VIEW_SHARE of the air time, never two within 60 s)
    if(s!==table){const on=run(new WorldDirector(7,{cast,stories:true}),s),at=(k:string)=>+k.split('|')[1];
      let views=0;for(let i=0;i<on.length;i++){const t0=Math.max(30,at(on[i])),t1=i+1<on.length?at(on[i+1]):300;if(on[i].startsWith('landmark:')&&t1>t0)views+=t1-t0;}
      assert.ok(views/270<=.15+1e-9,`switch on, cast ${cast}, stories ${s?'[]':'absent'}: views ${(100*views/270).toFixed(1)}% of the air time`);
      const starts=on.filter(k=>k.startsWith('landmark:')&&at(k)>=30).map(at);
      for(let i=1;i<starts.length;i++)assert.ok(starts[i]-starts[i-1]>=60-1e-9,'views at '+starts.join());}
    assert.deepEqual(run(new WorldDirector(7,{cast}),s),main,`switch off, cast ${cast}, stories ${s===table?'live':s?'[]':'absent'}`);
  }
  assert.notDeepEqual(run(new WorldDirector(7,{cast:true,stories:true}),table),main,'switch on, the live story changes the choices');
});

test('#7069: with nobody else worth a shot, no walker and views waiting their turn, the floor still turns away (to another Soul), and no choice is held past HOLD_LIMIT', () => {
  // the reel's Eden take: two Souls together, the rest standing about, town views present; each shot is remembered as
  // the rundown closes it, a story's at W (a wide: views then wait their turn, #6511), and the others are soon all shown
  // in the last 2 minutes (#6507's return bound). Main held the story 60 to 83 s at a time, 92 to 95% of every 2 minutes.
  for(const seed of [1,2,3,4,5]){
    const d=new WorldDirector(seed,{cast:true,stories:true}),shot:{t:number;c:DirectorChoice|null}[]=[];
    let before:Story[]|null=null,on:{key:string;t0:number}|null=null;
    for(let t=0;t<300;t+=.25){
      const input={bodies:[body('d',0,0),body('e',1,0),body('a',30,-20),body('b',-25,10),body('c',-26,40),body('f',50,50)],speaking:new Map(),now:t,landmarks:L};
      before=stories({activities:[{id:'x',started:true,members:[{body:'d'},{body:'e'}]}],bodies:input.bodies,speaking:input.speaking,now:t,before});
      const c=d.choose({...input,stories:before});shot.push({t,c});
      const k=c?.key??'none';
      if(on?.key!==k){if(on)d.remember({key:on.key,souls:[],t0:on.t0,t1:t,scale:on.key.startsWith('landmark:')?'A':'W',move:'push',view:null,place:null,tier:null});on={key:k,t0:t};}
    }
    const runs:number[]=[];let t0=0;shot.forEach((x,i)=>{if(i&&x.c?.key!==shot[i-1].c?.key){runs.push(x.t-t0);t0=x.t;}});runs.push(300-t0);
    assert.ok(Math.max(...runs)<=HOLD_LIMIT+MIN_CUT,`seed ${seed}: a choice held ${Math.max(...runs)} s: ${keys(shot).join(' ')}`);
    assert.ok(shot.some(x=>x.t>=60&&x.c?.kind==='subjects'&&x.c.tier!==1),'the floor turns away to a Soul standing about: '+keys(shot).join(' '));
    for(let end=120;end<=300;end+=5){
      const w=shot.filter(x=>x.t>=end-120&&x.t<end),share=w.filter(x=>tier1(x.c)).length/w.length;
      assert.ok(share>=FLOOR_LOW&&share<=FLOOR_HIGH+.01,`seed ${seed}: ${(share*100).toFixed(1)}% in the 2 minutes to ${end} s: ${keys(shot).join(' ')}`);
    }
  }
});
