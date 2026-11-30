import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import {registerHooks} from 'node:module';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {WorldModel,coreLibrary} from '@souls/world-compiler';
import {TakePeople} from '../../../../mars/viewer/app/engine-view/take-replay.ts';
import {GESTURE_FADE,setHumanGround} from '../../../../mars/viewer/app/engine-view/humans.ts';
import {templateFromGltf} from '../../../../mars/viewer/app/engine-view/people.ts';
import {CHARACTER_WIRE} from '../../../../mars/viewer/app/engine-view/character-wire.ts';
import type {HeldPicture} from '../../../../mars/viewer/app/engine-view/held-projection.ts';
import type {Take} from '../../../../mars/viewer/engine/take/types.ts';
import {chunkOf} from './takes.ts';
import {CreatorKinds,setHeldKinds} from './creator-kinds.ts';
import '../gen-mesh/kit.mesh.ts';

// E309 (#5439): a sip holds the idle look-around back and lets it return over GESTURE_FADE, from the recorded moves and
// the clock. Nothing drawn steps and no free hand snaps: when a sip ends or is cut, when the next starts before the
// look-around is back, and when the bowl leaves the hand. The clip raises the right hand at about 10 s on this clock.
const Q=2**30,SEC=1e6,STEP=2e-5,SPEED=.15,HAND={left:['souls:hand-left',7,'L','R'],right:['souls:hand-right',4,'R','L']} as const;
type Hand=keyof typeof HAND;
type Entry={id:string;kind:string;parent:string;slot:number;pos:readonly[0,0,0];rot:readonly[number,0,0,0];fields:object};
type Move={name:string;body:string;run:string;contact:string;start:number;ends:number[];target:string;limbs:string[];ended?:{at:number;how:string}};
const bowl=(hand:Hand,id='bowl',body='native-holder'):Entry=>({id,kind:'eden:soup_bowl@aa',parent:body,slot:HAND[hand][1],pos:[0,0,0],rot:[Q,0,0,0],fields:{28:2}});
const sip=(hand:Hand,at:number,cut?:number,target='bowl',how='interrupted'):Move=>({name:'souls:consume@1',body:'native-holder',target,run:'run-'+at,limbs:[HAND[hand][0],'souls:voice'],contact:'bite',
  start:Math.round(at*SEC),ends:[.8,2,2.6].map(x=>Math.round((at+x)*SEC)),...(cut===undefined?{}:{ended:{at:Math.round(cut*SEC),how}})});
type Scene={sets:[number,Entry[]][];moves:Move[];taker?:[number,Entry[]][]};

test('a sip lets the look-around back without a step or a snap (E309)',async context=>{
  const dir=fileURLToPath(new URL('../../../../mars/viewer/public/modular/environment/',import.meta.url)),loader=new GLTFLoader();
  const load=async(file:string)=>{const b=await readFile(dir+'/'+file);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength) as ArrayBuffer,'');};
  (globalThis as {location?:unknown}).location??=new URL('http://offline.invalid/w/fixture');
  const index=new URL('../gen-mesh/index.ts',import.meta.url).href,hook=registerHooks({load(url,c,next){return url===index?{format:'module',shortCircuit:true,source:"export {meshFor} from './registry.ts';"}:next(url,c);}});
  const {WorldEntityLayer}=await import('../WorldEntityLayer.ts').finally(()=>hook.deregister());
  const layer=new WorldEntityLayer(p=>p),world=new WorldModel({constants:{ground:'land'},seed:'sip-return'});world.library=coreLibrary();(layer as unknown as {model:WorldModel}).model=world;
  const entry=readFileSync(new URL('../../../../content/kinds/food/soup_bowl.json',import.meta.url)),kinds=new CreatorKinds();
  kinds.apply([{id:'entry:bowl',kind:'souls:kind',parent:null,defines:'eden:soup_bowl@aa',entry}],[]);setHeldKinds(kinds);setHumanGround(()=>0);
  try{
    for(const model of ['woman','casual'] as const){
      const wire=CHARACTER_WIRE[model],mesh=await load(wire.mesh);mesh.animations=(await load(wire.clips)).animations;const template=templateFromGltf(model,mesh);
      const person=(id:string,native:string,x:number,sets:[number,Entry[]][],moves:Move[])=>({entity:id,soul:id,name:id,heading:.7,samples:[{at:0,p:[x,0,3000]}],
        heldEntries:sets.map(([at,entries])=>({observedAt:Math.round(at*SEC),entries})),...(moves.length?{consumes:moves}:{}),
        look:{family:'humanoid',model,params:{},nativeBody:native,nativeKindHash:'ab'.repeat(32),nativeResources:[['souls:hand-left',2,7],['souls:hand-right',2,4]]}});
      const open=(s:Scene)=>{const bodies=[person('holder','native-holder',2000,s.sets,s.moves),...(s.taker?[person('taker','native-taker',3200,s.taker,[])]:[])];
        const p=new TakePeople(chunkOf(bodies as never,0,{rulesVersion:'sip-return',datetime:null},400).take as unknown as Take,{heldPicture:(e,mode)=>layer.heldPicture(e,mode)});
        p.setTemplates([template]);p.setBodyTemplates(new Map([[model,template]]));return p;};
      const draw=(p:TakePeople,t:number)=>{p.show(t,9000+t);const h=p.bodyObject('holder')!;h.updateMatrixWorld(true);return h;};
      const pictures=(p:TakePeople,who='holder')=>(p as unknown as {humans:{heldPictures:Map<string,Map<string,{picture:HeldPicture}>>}}).humans.heldPictures.get(who);
      const skin=(h:THREE.Object3D)=>{const out:THREE.Vector3[]=[];h.traverse(o=>{const m=o as THREE.SkinnedMesh;if(!m.isSkinnedMesh||!m.userData.bodyDraw||!m.visible)return;
        const n=m.geometry.getAttribute('position').count;for(let i=0;i<n;i+=3)out.push(m.getVertexPosition(i,new THREE.Vector3()).applyMatrix4(m.matrixWorld));});assert(out.length>1000);return out;};
      const thingPoints=(p:TakePeople,id:string)=>{const o=pictures(p)?.get(id)?.picture.object,out:THREE.Vector3[]=[];o?.updateMatrixWorld(true);
        o?.traverse(c=>{const m=c as THREE.Mesh;if(!m.isMesh)return;const a=m.geometry.getAttribute('position');for(let i=0;i<a.count;i++)out.push(new THREE.Vector3().fromBufferAttribute(a as THREE.BufferAttribute,i).applyMatrix4(m.matrixWorld));});return out;};
      const apart=(a:THREE.Vector3[],b:THREE.Vector3[])=>{assert.equal(a.length,b.length);return a.reduce((w,x,i)=>Math.max(w,x.distanceTo(b[i])),0);};
      /** The most the skin (and each named thing) moves across 0.1 us at `at`: its position and its turn together. */
      const stepAt=(s:Scene,at:number,things:string[])=>{const p=open(s);try{const look=(t:number)=>[skin(draw(p,t)),...things.map(id=>thingPoints(p,id))];
        const a=look(at-5e-8),b=look(at+5e-8);return Math.max(...a.map((x,i)=>x.length||b[i].length?apart(x,b[i]):0));}finally{p.dispose();}};
      /** The most a wrist moves in 50 ms (three 60 Hz pictures) between two moments. */
      const speed=(p:TakePeople,bone:string,from:number,to:number)=>{const at:THREE.Vector3[]=[];for(let t=from;t<=to;t+=1/60)at.push(draw(p,t).getObjectByName(bone)!.getWorldPosition(new THREE.Vector3()));
        let most=0;for(let i=3;i<at.length;i++)most=Math.max(most,at[i].distanceTo(at[i-3]));return most;};
      /** A seek to `t` against playing up to it from `from`, over the whole skin. */
      const seekGap=(s:Scene,from:number,t:number)=>{const played=open(s),sought=open(s);try{for(let x=from;x<t;x+=1/30)draw(played,x);return apart(skin(draw(played,t)),skin(draw(sought,t)));}finally{played.dispose();sought.dispose();}};
      for(const hand of ['left','right'] as const)await context.test(model+' '+hand,async sub=>{
        const other=hand==='left'?'right':'left',free='Wrist'+HAND[hand][3],held:[number,Entry[]][]=[[0,[]],[.1,[bowl(hand)]]],label=model+' '+hand;
        const report=(what:string,bad:string[])=>assert.equal(bad.length,0,label+' '+what+': '+bad.slice(0,8).join('; ')+(bad.length>8?'; and '+(bad.length-8)+' more':''));

        await sub.test('the free hand never snaps',()=>{
          const most:Record<string,[number,string]>={},bad:string[]=[];
          const note=(what:string,v:number,where:string)=>{if(v>(most[what]?.[0]??0))most[what]=[v,where];if(v>SPEED)bad.push(`${what} ${v.toFixed(3)} (${where})`);};
          const measure=(what:string,s:Scene,from:number,to:number,where:string)=>{const p=open(s);try{note(what,speed(p,free,from,to),where);}finally{p.dispose();}};
          for(let at=6.5;at<=13;at+=.25){
            const whole=open({sets:held,moves:[sip(hand,at)]});
            try{note('raise',speed(whole,free,at,at+.9),'sip '+at);note('lower and return',speed(whole,free,at+1.95,at+3.6),'sip '+at);}finally{whole.dispose();}
            for(const after of [.8,1.2,1.8])measure('cut',{sets:held,moves:[sip(hand,at,at+after)]},at+after-.05,at+after+1.6,`sip ${at} cut ${after}`);
            for(const gap of [.1,.6])measure('second sip',{sets:held,moves:[sip(hand,at,at+1.2),sip(hand,at+1.2+gap)]},at+1.15,at+1.2+gap+2.1,`sip ${at} cut 1.2, again after ${gap}`);
          }
          const plain=open({sets:held,moves:[]});try{note('no sip',speed(plain,free,6.5,16),'');}finally{plain.dispose();}
          console.log('hand',label,'most metres in 50 ms',JSON.stringify(Object.fromEntries(Object.entries(most).map(([k,[v,w]])=>[k,v.toFixed(3)+(w?' '+w:'')]))));
          report('free hand over '+SPEED+' m in 50 ms',bad);
        });

        await sub.test('a seek draws what playing draws',()=>{
          const cases:[string,Scene,number][]=[
            ['the sip',{sets:held,moves:[sip(hand,9)]},9.4],['the mouth',{sets:held,moves:[sip(hand,9)]},10.5],['lowering',{sets:held,moves:[sip(hand,8)]},10.3],['the return',{sets:held,moves:[sip(hand,8)]},10.9],
            ['a cut',{sets:held,moves:[sip(hand,9,10.2)]},10.35],['after a cut',{sets:held,moves:[sip(hand,9,10.2)]},11],
            ['a second sip',{sets:held,moves:[sip(hand,9,10),sip(hand,10.1)]},10.4],['the second sip at the mouth',{sets:held,moves:[sip(hand,9,10),sip(hand,10.1)]},11.2],['the second return',{sets:held,moves:[sip(hand,9,10),sip(hand,10.1,10.5)]},11]];
          const gaps=cases.map(([what,s,t])=>[what,seekGap(s,8,t)] as const);
          console.log('seek',label,'um',JSON.stringify(Object.fromEntries(gaps.map(([k,v])=>[k,+(v*1e6).toFixed(2)]))));
          report('seek and play differ by over 20 um',gaps.filter(([,v])=>!(v<STEP)).map(([k,v])=>k+' '+(v*1e6).toFixed(1)+' um'));
        });

        await sub.test('nothing steps when the next sip starts early',()=>{
          const both:[number,Entry[]][]=[[0,[]],[.1,[bowl(hand),bowl(other,'bowl2')]]],cases:[string,Scene,number[],string[]][]=[
            ['same hand, after a cut',{sets:held,moves:[sip(hand,9,10),sip(hand,10.1)]},[10,10.1,10.3,10.9,12.1,12.7],['bowl']],
            ['same hand, in the return',{sets:held,moves:[sip(hand,7.5),sip(hand,10.6)]},[9.5,10.1,10.6,11.4,12.6],['bowl']],
            ['same hand, its claim taken',{sets:held,moves:[sip(hand,8,10,'bowl','claim-taken'),sip(hand,9.2)]},[9.2,10,10.3,11.2,11.8],['bowl']],
            ['the other hand, another bowl',{sets:both,moves:[sip(hand,9,10),sip(other,10.1,undefined,'bowl2')]},[10,10.1,10.3,10.9],['bowl','bowl2']],
            ['the other hand named, the same bowl',{sets:held,moves:[sip(hand,9,10),sip(other,10.1)]},[10,10.1,10.3],['bowl']],
            ['the same bowl, moved to the other hand',{sets:[...held,[10.1,[bowl(other)]]],moves:[sip(hand,9,10),sip(other,10.2)]},[10,10.2,10.5,11],['bowl']],
            ['the same hand, another bowl',{sets:[...held,[10.1,[bowl(hand,'bowl2')]]],moves:[sip(hand,9,10),sip(hand,10.2,undefined,'bowl2')]},[10,10.2,10.5,11],['bowl2']]];
          const steps=cases.map(([what,s,times,things])=>[what,...times.map(t=>[t,stepAt(s,t,things)] as [number,number]).reduce((a,b)=>b[1]>a[1]?b:a)] as const);
          // where the world itself moves the bowl to another hand or swaps it, the body still may not step
          for(const [what,s] of [cases[5],cases[6]])steps.push([what+' (body, as the world moves it)',10.1,stepAt(s,10.1,[])]);
          console.log('early',label,'largest step, um',JSON.stringify(Object.fromEntries(steps.map(([k,t,v])=>[k,+(v*1e6).toFixed(2)+' at '+t]))));
          report('a step over 20 um',steps.filter(([,,v])=>!(v<STEP)).map(([k,t,v])=>k+' at '+t+': '+(v*1e6).toFixed(0)+' um'));
        });

        await sub.test('nothing steps or snaps when the bowl leaves the hand',()=>{
          // put down and dropped are the same facts for this body (its hand is empty) and the world draws the thing;
          // the world may or may not end the move as it leaves. Handed over, the taker holds it.
          const bad:string[]=[],seen:Record<string,string>={};
          for(const [when,at,leaves] of [['the sip',9,10.2],['lowering',8,10.25],['the return',7.5,10.2]] as const)for(const [how,cut,hands] of [['put down or dropped, move runs on',false,false],['put down or dropped, move ended',true,false],['handed over',true,true]] as const){
            const s:Scene={sets:[...held,[leaves,[]]],moves:[sip(hand,at,cut?leaves:undefined)],...(hands?{taker:[[0,[]],[leaves,[bowl('right','bowl','native-taker')]]] as [number,Entry[]][]}:{})};
            const what=when+', '+how,step=stepAt(s,leaves,[]),p=open(s),plain=open({sets:s.sets,moves:[]});
            try{
              // not an empty check: the bowl is in the hand just before, gone just after, and the look-around is held back
              draw(p,leaves-5e-8);assert(pictures(p)?.get('bowl'),label+' '+what+': held until it leaves');
              draw(p,leaves+5e-8);assert.equal(pictures(p)?.get('bowl'),undefined,label+' '+what+': gone as it leaves');
              const head=(x:TakePeople)=>draw(x,leaves).getObjectByName('Head')!.getWorldQuaternion(new THREE.Quaternion());
              const turned=head(p).angleTo(head(plain))*180/Math.PI;
              const fast=speed(p,free,leaves-.1,leaves+2.2);draw(p,leaves+.05);
              assert.equal(pictures(p)?.get('bowl'),undefined,label+' '+what+': the bowl is not kept in the hand it left');
              if(hands)assert(pictures(p,'taker')?.get('bowl'),label+' '+what+': the taker holds it');
              const gap=Math.max(seekGap(s,leaves-1,leaves+.2),seekGap(s,leaves-1,leaves+.9));
              if(!(turned>1))bad.push(what+' does not hold the look-around back: '+turned.toFixed(2)+' deg');seen[what]=`head ${turned.toFixed(1)} deg, step ${(step*1e6).toFixed(1)} um, free hand ${fast.toFixed(3)} m, seek ${(gap*1e6).toFixed(2)} um`;
              if(!(step<STEP))bad.push(what+' steps '+(step*1e3).toFixed(2)+' mm');if(fast>SPEED)bad.push(what+' free hand '+fast.toFixed(3)+' m');if(!(gap<STEP))bad.push(what+' seek '+(gap*1e6).toFixed(1)+' um');
            }finally{p.dispose();plain.dispose();}
          }
          console.log('leaves',label,JSON.stringify(seen));
          report('the bowl leaves',bad);
        });
      });
    }
    assert.equal(GESTURE_FADE,1.4,'take-gestures.ts consumeFacts keeps an earlier move for this long');
  }finally{setHeldKinds(null);setHumanGround(null);layer.dispose();}
});
