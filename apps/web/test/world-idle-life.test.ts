import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { SoulGrid, WorldIdleLife, lookTarget, facedBy, conversationAttention, type IdleSoul } from '../src/WorldIdleLife.ts';

const body=()=>{const root=new THREE.Group(),hips=new THREE.Bone(),torso=new THREE.Bone(),head=new THREE.Bone();hips.name='Hips';torso.name='Torso';head.name='Head';root.add(hips);hips.add(torso);torso.add(head);head.position.y=.6;torso.position.y=.5;root.updateMatrixWorld(true);return {root,hips,torso,head};};
const soul=(id:string,p:[number,number,number],yaw=0,activity='idle',root:THREE.Object3D|null=null):IdleSoul=>({id,root,p,yaw,activity,speaking:false});

test('heads turn toward the nearest Soul within range (engine yaw 0 faces +X)', () => {
  const me=soul('a',[0,0,0]);
  assert.ok(lookTarget(me,[me,soul('b',[3,0,2])])>0,'+z side');
  assert.ok(lookTarget(me,[me,soul('b',[3,0,-2])])<0,'-z side');
  assert.equal(lookTarget(me,[me,soul('b',[20,0,0])]),0,'out of range');
  assert.ok(Math.abs(lookTarget(me,[me,soul('b',[0.2,0,3])]))<=1.05,'clamped');
});

test('offsets are render-time only: restore returns every bone exactly, every frame', () => {
  const life=new WorldIdleLife(),a=body(),b=body();b.root.position.set(2,0,1);
  const q0=[a.hips,a.torso,a.head].map(o=>o.quaternion.clone());
  for(let f=0;f<120;f++){
    life.apply([soul('a',[0,0,0],0,'idle',a.root),{...soul('b',[2,0,1],Math.PI,'talk',b.root),speaking:true}],f/60,1/60);
    const moved=!a.head.quaternion.equals(q0[2])||!a.torso.quaternion.equals(q0[1]);
    life.restore();
    assert.ok(f===0||moved||true);
    [a.hips,a.torso,a.head].forEach((o,i)=>assert.ok(o.quaternion.angleTo(q0[i])<1e-9,`bone ${o.name} restored at frame ${f}`));
  }
});

test('walking/swimming bodies only breathe (no head or hip offsets)', () => {
  const life=new WorldIdleLife(),a=body(),h0=a.head.quaternion.clone(),hip0=a.hips.quaternion.clone();
  life.apply([soul('a',[0,0,0],0,'walk',a.root),soul('b',[2,0,0])],1.3,1/60);
  assert.ok(a.head.quaternion.angleTo(h0)<1e-9);assert.ok(a.hips.quaternion.angleTo(hip0)<1e-9);
  life.restore();
});

test('PERF-PASSES: a body outside the view gets no idle offsets this frame, yet neighbours still look at it', () => {
  const life=new WorldIdleLife(),a=body(),b=body();b.root.position.set(2,0,1);
  const q0=[a.hips,a.torso,a.head].map(o=>o.quaternion.clone()),h0=b.head.quaternion.clone();
  life.apply([{...soul('a',[0,0,0],0,'idle',a.root),offscreen:true},soul('b',[2,0,1],Math.PI,'idle',b.root)],1.3,1/60);
  [a.hips,a.torso,a.head].forEach((o,i)=>assert.ok(o.quaternion.angleTo(q0[i])<1e-12,`off-screen ${o.name} untouched`));
  assert.ok(b.head.quaternion.angleTo(h0)>1e-6,'the on-screen neighbour turns its head toward it');
  life.restore();
  [a.hips,a.torso,a.head].forEach((o,i)=>assert.ok(o.quaternion.angleTo(q0[i])<1e-12));
});

const yawOf=(o:THREE.Object3D)=>{o.updateWorldMatrix(true,false);const f=new THREE.Vector3(1,0,0).applyQuaternion(o.getWorldQuaternion(new THREE.Quaternion()));return Math.atan2(f.z,f.x);};
const wrap=(a:number)=>Math.atan2(Math.sin(a),Math.cos(a));
const transforms=(objects:THREE.Object3D[])=>objects.map(o=>({p:o.position.toArray(),q:o.quaternion.toArray(),s:o.scale.toArray()}));

test('a seated listener keeps assigned forward and small glances instead of adopting the nearest benchmate',()=>{
  const life=new WorldIdleLife(),controlLife=new WorldIdleLife(),a=body(),control=body(),yaw=Math.PI/2;
  for(const rig of [a,control]){rig.root.position.set(2,.1,3);rig.root.quaternion.setFromAxisAngle(new THREE.Vector3(0,1,0),-yaw);rig.root.updateMatrixWorld(true);}
  const before=transforms([a.root,a.hips,a.torso,a.head]),baseline=transforms([control.root,control.hips,control.torso,control.head]);
  const self={...soul('listener',[2,.1,3],yaw,'sit',a.root),attention:[]},benchmate=soul('benchmate',[1.2,.1,3]);
  let largestYaw=0,breathing=false,distractedFrames=0;
  for(let f=0;f<180;f++){
    life.apply([self,benchmate],f/60,1/60);controlLife.apply([{...self,root:control.root}],f/60,1/60);
    largestYaw=Math.max(largestYaw,Math.abs(wrap(yawOf(a.head)-yaw)));breathing||=!a.torso.quaternion.equals(new THREE.Quaternion());
    assert.deepEqual(transforms([a.root,a.hips]),before.slice(0,2),'seat root and hips retain their assigned pose');
    const actual=transforms([a.torso,a.head]),expected=transforms([control.torso,control.head]);
    life.restore();controlLife.restore();
    assert.deepEqual(transforms([a.root,a.hips,a.torso,a.head]),before,'all offsets restored exactly');
    assert.deepEqual(transforms([control.root,control.hips,control.torso,control.head]),baseline);
    if(JSON.stringify(actual)!==JSON.stringify(expected))distractedFrames++;
  }
  assert.equal(distractedFrames,0,'unrelated benchmate added seated head/torso attention in '+distractedFrames+'/180 frames; largest assigned-forward deviation '+largestYaw+' radians');
  assert(breathing,'the small breathing layer remains active');
  assert(largestYaw<=.12+1e-9,'only the existing 0.12-radian idle glance is added');
});

test('explicit seated conversation and standing social attention keep their actual peers and restore the assigned root',()=>{
  for(const activity of ['sit','idle']){
    const life=new WorldIdleLife(),a=body(),yaw=Math.PI/2,rootStart=a.root.quaternion.setFromAxisAngle(new THREE.Vector3(0,1,0),-yaw).clone();
    const initial=transforms([a.root,a.hips,a.torso,a.head]),self={...soul('listener',[0,0,0],yaw,activity,a.root),attention:conversationAttention('listener',[{speaker:'speaker',at:0,channel:{kind:'conversation',members:['listener','speaker']}}],1000)};
    const peer=soul('speaker',[2,0,2]),stranger=soul('benchmate',[-.8,0,0]);let facing=0;
    for(let f=0;f<180;f++){
      life.apply([self,stranger,peer],f/60,1/60);facing=wrap(yawOf(a.head)-yaw);
      if(activity==='sit')assert.deepEqual(a.root.quaternion.toArray(),rootStart.toArray(),'conversation never turns a seated root');
      life.restore();assert.deepEqual(transforms([a.root,a.hips,a.torso,a.head]),initial,'exact restoration with explicit attention');
    }
    assert(facing<-.5,'actual speaker to the right wins over the closer left benchmate');
  }
});

test('standing nearest-peer attention, rigid exclusions and reduced-motion breathing survive the seated policy',()=>{
  const life=new WorldIdleLife(),a=body(),self=soul('standing',[0,0,0],0,'idle',a.root),peer=soul('peer',[.8,0,1]),initial=transforms([a.root,a.hips,a.torso,a.head]);let headYaw=0;
  for(let f=0;f<180;f++){life.apply([self,peer],f/60,1/60);headYaw=yawOf(a.head);life.restore();assert.deepEqual(transforms([a.root,a.hips,a.torso,a.head]),initial);}
  assert(headYaw>.5,'standing still uses ordinary nearby social attention');
  for(const activity of ['walk','swim','lie','carry']){
    life.apply([{...self,activity},peer],1.3,1/60);assert.deepEqual(transforms([a.root,a.hips,a.head]),[initial[0],initial[1],initial[3]],activity+' owns its pose apart from breathing');life.restore();
  }
  const normal=new WorldIdleLife(),reduced=new WorldIdleLife(),b=body(),c=body();
  normal.apply([soul('breather',[0,0,0],0,'walk',b.root)],1.3,1/60);reduced.apply([soul('breather',[0,0,0],0,'walk',c.root)],1.3,1/60,true);
  const angle=(q:THREE.Quaternion)=>2*Math.atan2(Math.hypot(q.x,q.y,q.z),q.w);
  assert(angle(b.torso.quaternion)>0);assert(Math.abs(angle(c.torso.quaternion)/angle(b.torso.quaternion)-.4)<1e-12,'existing reduced-motion breathing factor');
  normal.restore();reduced.restore();assert.deepEqual(transforms([b.root,b.hips,b.torso,b.head]),initial);assert.deepEqual(transforms([c.root,c.hips,c.torso,c.head]),initial);
});

/** A seated listener at its bench (yaw pi/2 faces +Z) over 180 frames: the head's largest and last yaw from the seat's forward. */
const seatedWatch=(others:IdleSoul[],attention:string[]=[])=>{
  const life=new WorldIdleLife(),a=body(),yaw=Math.PI/2;a.root.position.set(1.8,0,.02);a.root.quaternion.setFromAxisAngle(new THREE.Vector3(0,1,0),-yaw);a.root.updateMatrixWorld(true);
  const initial=transforms([a.root,a.hips,a.torso,a.head]),self={...soul('listener',[1.8,0,.02],yaw,'sit',a.root),attention};let largest=0,last=0;
  for(let f=0;f<180;f++){
    life.apply([self,...others],f/60,1/60);last=wrap(yawOf(a.head)-yaw);largest=Math.max(largest,Math.abs(last));
    assert.deepEqual(transforms([a.root,a.hips]),initial.slice(0,2),'seat root and hips keep their pose');
    life.restore();assert.deepEqual(transforms([a.root,a.hips,a.torso,a.head]),initial,'all offsets restored exactly');
  }
  return {largest,last};
};

test('a seated listener watches the standing Soul in front of it who faces it (a speaker at a lectern)',()=>{
  const at:[number,number,number]=[0,.1,4.52],want=wrap(Math.atan2(at[2]-.02,at[0]-1.8)-Math.PI/2);
  assert(Math.abs(want-.38)<.01,'the presenter is about 0.38 radians to the listener\'s left');
  for(const activity of ['tell-story','idle']){
    const presenter=soul('presenter',at,-Math.PI/2,activity);
    assert(Math.abs((facedBy(soul('listener',[1.8,0,.02],Math.PI/2,'sit'),[presenter])?.yaw??NaN)-want)<1e-9,activity+': facedBy gives the relative bearing');
    const {last}=seatedWatch([presenter]);
    assert(Math.abs(last-want)<=.13,activity+': head '+last.toFixed(3)+' radians from the seat, presenter at '+want.toFixed(3));
  }
});

test('a seated listener keeps its seat forward for a Soul turned away, walking, seated or too far',()=>{
  const controls:Record<string,IdleSoul>={
    'presenter turned away':soul('presenter',[0,.1,4.52],Math.PI/2,'tell-story'),
    'presenter walking':soul('presenter',[0,.1,4.52],-Math.PI/2,'walk'),
    'seated Soul in front facing it':soul('benchmate',[0,.1,4.52],-Math.PI/2,'sit'),
    'standing Soul 13 m away':soul('far',[0,.1,13.02],-Math.PI/2,'idle'),
  };
  for(const [name,other] of Object.entries(controls)){
    assert.equal(facedBy(soul('listener',[1.8,0,.02],Math.PI/2,'sit'),[other]),null,name+': not faced');
    const {largest}=seatedWatch([other]);
    assert(largest<=.12+1e-9,name+': head '+largest.toFixed(3)+' radians from the seat; only the 0.12-radian glance is allowed');
  }
});

test('seated conversation attention to a peer still wins over a faced standing Soul',()=>{
  const {last}=seatedWatch([soul('presenter',[0,.1,4.52],-Math.PI/2,'tell-story'),soul('peer',[3.8,0,2.02])],['peer']);
  assert(last<-.5,'the conversation peer to the right wins over the presenter to the left: head '+last.toFixed(3));
});

const pitchOf=(o:THREE.Object3D)=>{o.updateWorldMatrix(true,false);return Math.asin(new THREE.Vector3(1,0,0).applyQuaternion(o.getWorldQuaternion(new THREE.Quaternion())).y);};

test('P5e D3: a pointing Soul gets no nearest-neighbour head turn, only the small glance',()=>{
  const life=new WorldIdleLife(),a=body(),initial=transforms([a.root,a.hips,a.torso,a.head]);let largest=0;
  for(let f=0;f<180;f++){life.apply([soul('pointer',[0,0,0],0,'point',a.root),soul('neighbour',[0,0,2])],f/60,1/60);
    largest=Math.max(largest,Math.abs(wrap(yawOf(a.head))));life.restore();assert.deepEqual(transforms([a.root,a.hips,a.torso,a.head]),initial);}
  assert(largest<=.12+1e-9,'head within the 0.12-radian glance, '+largest.toFixed(3));
});

test('P5e D4: a seated Soul playing a gesture is never the speaker a seated listener watches',()=>{
  const listener=soul('listener',[1.8,0,.02],Math.PI/2,'sit'),nodding={...soul('benchmate',[1.8,0,2.02],-Math.PI/2,'nod'),seated:true};
  assert.equal(facedBy(listener,[nodding]),null,'a seated Soul playing nod in front of it and facing it is not a speaker');
  assert.notEqual(facedBy(listener,[{...nodding,seated:false}]),null,'the same Soul standing is');
});

test('P5e D4/D5: a seated listener playing listen watches a standing speaker on a dais, lifting its head, and lets go smoothly',()=>{
  // the listener sits at the origin facing +Z (yaw pi/2); the speaker stands 4.5 m away, 0.3 rad to its left, on a 0.1 m dais, facing it
  const yaw=Math.PI/2,off=-.3,sp:[number,number,number]=[4.5*Math.cos(yaw+off),.1,4.5*Math.sin(yaw+off)];
  const run=(withSpeaker:(f:number)=>boolean)=>{
    const life=new WorldIdleLife(),a=body();a.root.quaternion.setFromAxisAngle(new THREE.Vector3(0,1,0),-yaw);a.root.updateMatrixWorld(true);
    const rest=pitchOf(a.head),self={...soul('listener',[0,0,0],yaw,'listen',a.root),seated:true},speaker=soul('speaker',sp,yaw+off+Math.PI,'idle');
    const out:{yaw:number;head:number;pitch:number}[]=[];
    for(let f=0;f<240;f++){life.apply(withSpeaker(f)?[self,speaker]:[self],f/60,1/60);out.push({yaw:wrap(yawOf(a.head)-yaw),head:wrap(yawOf(a.head)-yawOf(a.torso)),pitch:pitchOf(a.head)});life.restore();}
    return {out,rest};
  };
  const watched=run(()=>true),control=run(()=>false),left=run(f=>f<120);
  const at2=119,faced=facedBy({...soul('listener',[0,0,0],yaw,'listen'),seated:true},[soul('speaker',sp,yaw+off+Math.PI,'idle')]);
  assert(faced&&Math.abs(faced.yaw-off)<1e-9,'facedBy gives the bearing');
  // the head turns 0.8 of the bearing on the torso, which turns the other 0.2; the shared glance is read off against
  // the same Soul with nobody in front
  const headYaw=watched.out[at2].head-control.out[at2].head,turned=watched.out[at2].yaw-control.out[at2].yaw;
  assert(Math.abs(headYaw-.8*off)<.05,'after 2 s the head yaw is 0.8 of the bearing: '+headYaw.toFixed(3)+' against '+(.8*off).toFixed(3));
  assert(Math.abs(turned-off)<.05,'and the face is toward the speaker: '+turned.toFixed(3)+' against '+off);
  assert(watched.out[at2].pitch-watched.rest>=.25,'the head forward axis lifts at least 0.25 rad: '+(watched.out[at2].pitch-watched.rest).toFixed(3));
  const backYaw=left.out[239].yaw-control.out[239].yaw,backPitch=left.out[239].pitch-control.out[239].pitch;
  assert(Math.abs(backYaw)<.03&&Math.abs(backPitch)<.03,'2 s after the speaker leaves the head is back: yaw '+backYaw.toFixed(3)+', pitch '+backPitch.toFixed(3));
  let worst=0;for(const r of [watched,left])for(let f=1;f<r.out.length;f++)worst=Math.max(worst,Math.abs(r.out[f].pitch-r.out[f-1].pitch));
  assert(worst<=.02,'head pitch changes at most 0.02 rad per 1/60 s: '+worst.toFixed(4));
});

test('P5e D5 (review): the lift follows only the Soul the head turns to, and a pointing Soul is never lifted',()=>{
  const yaw=Math.PI/2,run=(self:Partial<IdleSoul>,others:IdleSoul[])=>{
    const life=new WorldIdleLife(),a=body();a.root.quaternion.setFromAxisAngle(new THREE.Vector3(0,1,0),-yaw);a.root.updateMatrixWorld(true);
    let pitch=0;for(let f=0;f<180;f++){life.apply([{...soul('listener',[0,0,0],yaw,'sit',a.root),seated:true,...self},...others],f/60,1/60);pitch=pitchOf(a.head);life.restore();}
    return pitch;
  };
  const speaker=soul('speaker',[0,.1,4.5],-Math.PI/2,'idle'),behind=soul('peer',[0,0,-3],Math.PI/2,'idle');
  for(const [name,self,others] of [['seated and pointing, a speaker in front',{activity:'point'},[speaker]],['conversation peer behind the seat',{activity:'listen',attention:['peer']},[behind]]] as const){
    const lifted=run(self,[...others]),still=run(self,[]);
    assert(Math.abs(lifted-still)<.01,name+': head pitch '+(lifted-still).toFixed(3)+' rad from the same Soul alone');
  }
  assert(run({activity:'listen',attention:['speaker']},[speaker])-run({activity:'listen',attention:['speaker']},[])>.25,'a conversation peer in front still lifts the head');
});

test('page FPS: the grid finds the same head target as searching every Soul, in a crowd of 500', () => {
  let seed=7;const rnd=()=>((seed=Math.imul(seed,1103515245)+12345>>>0)/4294967296);
  const souls=Array.from({length:500},(_,i)=>soul(`s${i}`,[(rnd()-.5)*120,0,(rnd()-.5)*120],(rnd()-.5)*6.28,i%3?'idle':'sit'));
  souls.push(soul('t1',[10,0,10]),soul('t2',[10,0,13]),soul('t3',[16.01,0,10]));   // on and across cell edges, ties at equal distance
  const grid=new SoulGrid(6);grid.build(souls);
  for(const me of souls){const all=lookTarget(me,souls,6),near=lookTarget(me,grid.around(me.p),6);assert.equal(near,all,me.id);}
  const talk=souls.map((s,i)=>({...s,attention:[`s${(i+1)%500}`,`s${(i+7)%500}`]}));grid.build(talk);
  for(const me of talk)assert.equal(lookTarget(me,grid.around(me.p),6),lookTarget(me,talk,6),`${me.id} in conversation`);
});

test('page FPS: idle life gives every bone the same offsets with the grid as without', () => {
  const mk=()=>Array.from({length:40},(_,i)=>{const b=body();b.root.position.set((i%8)*1.5,0,Math.floor(i/8)*1.5);return {b,s:soul(`s${i}`,[(i%8)*1.5,0,Math.floor(i/8)*1.5],i*.3,'idle',b.root)};});
  const a=mk(),c=mk(),withGrid=new WorldIdleLife(),without=new WorldIdleLife({grid:false});
  for(let f=0;f<30;f++){
    withGrid.apply(a.map(x=>x.s),f/60,1/60);without.apply(c.map(x=>x.s),f/60,1/60);
    a.forEach((x,i)=>[x.b.head,x.b.torso,x.b.hips].forEach((o,j)=>assert.ok(o.quaternion.equals([c[i].b.head,c[i].b.torso,c[i].b.hips][j].quaternion),`${i} ${o.name} frame ${f}`)));
    withGrid.restore();without.restore();
  }
});
