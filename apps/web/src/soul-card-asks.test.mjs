// #6518 A2-A4: the owner's card offers three asks under an empty box, says why a sleeping Soul is away, and always has
// the camera on its Soul. Static renders from the card fixtures; the asks' taps run through SoulMessageBox's own hooks
// with a small stand-in dispatcher (no DOM here), so a tap reaches the box's own `send`.
import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {createRequire} from 'node:module';
import {build} from 'esbuild';
const require=createRequire(import.meta.url);
const dir=await mkdtemp(join(tmpdir(),'souls-soul-card-asks-'));
test.after(async()=>rm(dir,{recursive:true,force:true}));
globalThis.location={origin:'https://sim.eden.art',pathname:'/worlds/w/eden-2026/',search:'',hash:''};
globalThis.sessionStorage={getItem:()=>null,setItem(){},removeItem(){}};
// a Storage stand-in for the "×" (browser-storage.ts reads globalThis.localStorage)
const stored=new Map();
Object.defineProperty(globalThis,'localStorage',{configurable:true,value:{getItem:k=>stored.get(k)??null,setItem:(k,v)=>stored.set(k,String(v)),removeItem:k=>stored.delete(k)}});
const outfile=join(dir,'asks.cjs');
await build({stdin:{contents:`export {SoulCardView} from './SoulCard.tsx';export {SoulMessageBox,AgentMessageBoxView} from './AgentMessageBox.tsx';export {CARD_FIXTURES} from './soul-card-fixtures.ts';export {soulAsks,ASK_LOOK,ASK_WALK,ASK_TRY} from './soul-asks.ts';export {whyAway} from './soul-state.ts';import * as React from 'react';export {React};export {renderToStaticMarkup} from 'react-dom/server';`,resolveDir:new URL('.',import.meta.url).pathname,loader:'tsx'},outfile,bundle:true,format:'cjs',platform:'node',jsx:'automatic',loader:{'.css':'empty','.json':'json'},logLevel:'silent'});
const M=require(outfile),{SoulCardView,SoulMessageBox,AgentMessageBoxView,CARD_FIXTURES:F,soulAsks,whyAway,React,renderToStaticMarkup:render}=M;
const h=React.createElement;
const text=html=>html.replace(/<[^>]+>/g,'').replace(/&#x27;/g,"'").replace(/&quot;/g,'"').replace(/&amp;/g,'&');
const ASKS=soulAsks({others:[{name:'Wren'}]});
const askButtons=html=>[...html.matchAll(/<button[^>]*data-ask="1"[^>]*>([^<]*)<\/button>/g)].map(m=>m[1].replace(/&#x27;/g,"'"));

/** Runs a function component's hooks with a stand-in dispatcher: state persists between calls, effects run after each. */
function hooked(Component,props){
 const internals=React.__CLIENT_INTERNALS_DO_NOT_USE_OR_WARN_USERS_THEY_CANNOT_UPGRADE,slots=[];let i=0,effects=[];
 const H={useState(init){const k=i++;if(!(k in slots))slots[k]=typeof init==='function'?init():init;return [slots[k],v=>{slots[k]=typeof v==='function'?v(slots[k]):v;}];},
  useRef(init){const k=i++;if(!(k in slots))slots[k]={current:init};return slots[k];},
  useEffect(fn){i++;effects.push(fn);},useCallback(fn){i++;return fn;},useMemo(fn){i++;return fn();}};
 return ()=>{i=0;effects=[];const was=internals.H;internals.H=H;let el;try{el=Component(props);}finally{internals.H=was;}for(const f of effects)f();return el;};
}
/** The box's view element after a render: its props carry the asks shown and the handlers the buttons call. */
const tapButton=(viewEl,label)=>{
 // walk the view's own tree to the ask's button and press it, as a tap does
 const walk=n=>{if(!n||typeof n!=='object')return null;if(Array.isArray(n)){for(const c of n){const f=walk(c);if(f)return f;}return null;}
  if(n.type==='button'&&n.props?.children===label)return n;return walk(n.props?.children);};
 const button=walk(AgentMessageBoxView(viewEl.props));assert.ok(button,`a button "${label}"`);button.props.onClick();
};

test('A2: an owner\'s card with a sendable empty box shows the three asks as buttons, under the form',()=>{
 const html=render(h(SoulCardView,{...F.connected,asks:ASKS}));
 assert.deepEqual(askButtons(html),ASKS);
 assert.ok(html.indexOf('data-soul-asks="1"')>html.indexOf('agent-message-form'),'under the form');
 assert.match(html,/aria-label="Hide these suggestions"[^>]*>×</);
 // the visitor's card and the Reconnect card have no box and no asks
 assert.deepEqual(askButtons(render(h(SoulCardView,{...F['visitor-awake'],asks:ASKS}))),[]);
 assert.deepEqual(askButtons(render(h(SoulCardView,{...F['disconnected-asleep'],asks:ASKS}))),[]);
});

test('A2: a tap calls the box\'s own send with that exact text; after three sends they are gone',async()=>{
 const sent=[],box=hooked(SoulMessageBox,{name:'Mickey',inbox:null,send:async t=>{sent.push(t);return {};},draftKey:'soul:test:tap',asks:ASKS});
 let el=box();assert.deepEqual(el.props.asks,ASKS);
 tapButton(el,ASKS[1]);
 el=box();assert.deepEqual(el.props.asks,[],'hidden while it is being sent');assert.equal(el.props.sending,true);
 await new Promise(r=>setImmediate(r));
 el=box();assert.deepEqual(sent,['Go and say hello to Wren.']);assert.deepEqual(el.props.asks,ASKS,'back after one send');
 tapButton(el,ASKS[0]);await new Promise(r=>setImmediate(r));el=box();assert.deepEqual(el.props.asks,ASKS);
 // a typed message counts as well: the third send
 el.props.onText('hello');el=box();assert.deepEqual(el.props.asks,[],'hidden while the box has a draft');
 await el.props.onSend({preventDefault(){}});el=box();
 assert.deepEqual(sent,[ASKS[1],ASKS[0],'hello']);assert.deepEqual(el.props.asks,[],'gone after three sends');
 // a remount in this page keeps the count
 assert.deepEqual(hooked(SoulMessageBox,{name:'Mickey',inbox:null,send:async()=>({}),draftKey:'soul:test:tap',asks:ASKS})().props.asks,[]);
});

test('A2: "×" hides them for this Soul and is remembered; with storage blocked it lasts for the page',()=>{
 const props={name:'Mickey',inbox:null,send:async()=>({}),draftKey:'soul:test:close',asks:ASKS};
 const box=hooked(SoulMessageBox,props);let el=box();assert.deepEqual(el.props.asks,ASKS);
 el.props.onAsksClose();el=box();assert.deepEqual(el.props.asks,[]);
 assert.equal(stored.get('sim.asks.closed.soul:test:close'),'1');
 assert.deepEqual(hooked(SoulMessageBox,{...props,draftKey:'soul:test:other'})().props.asks,ASKS,'another Soul keeps its asks');
 // blocked storage (#6355): reading throws; the "×" still holds in this page
 const blocked=Object.getOwnPropertyDescriptor(globalThis,'localStorage');
 Object.defineProperty(globalThis,'localStorage',{configurable:true,get(){throw new Error('SecurityError');}});
 try{const b=hooked(SoulMessageBox,{...props,draftKey:'soul:test:blocked'});let e=b();assert.deepEqual(e.props.asks,ASKS);
  e.props.onAsksClose();e=b();assert.deepEqual(e.props.asks,[]);
  assert.deepEqual(hooked(SoulMessageBox,{...props,draftKey:'soul:test:blocked'})().props.asks,[],'for the page');}
 finally{Object.defineProperty(globalThis,'localStorage',blocked);}
});

test('A2: no asks while the world is unavailable (the box cannot send)',()=>{
 const el=hooked(SoulMessageBox,{name:'Mickey',inbox:{connected:false,lastSeenAt:null,latest:null,unavailable:true},send:async()=>({}),draftKey:'soul:test:down',asks:ASKS})();
 assert.deepEqual(el.props.asks,[]);
});

test('A3: asleep shows why, with the Soul\'s name; zombie its own line; awake none',()=>{
 const a=text(render(h(SoulCardView,F['disconnected-asleep'])));
 assert.match(a,/The world walked Mickey out of town to sleep an hour after its agent’s last act\. Its next act brings it back\./);
 const z=text(render(h(SoulCardView,F['disconnected-zombie'])));
 assert.match(z,/The world is walking Mickey out of town: its agent has not acted for an hour\. Its next act brings it back\./);
 for(const html of [render(h(SoulCardView,F.connected)),render(h(SoulCardView,F['connected-idle']))])assert.doesNotMatch(html,/data-why-away|out of town/);
 assert.doesNotMatch(render(h(SoulCardView,F['visitor-asleep'])),/data-why-away/,'the owner\'s card only');
 assert.doesNotMatch(a+z,/any message wakes/i);
 assert.equal(whyAway({state:'awake',doing:null,since:0},'Mickey'),null);assert.equal(whyAway(null,'Mickey'),null);
});

test('A4: owner, agent disconnected, body present: the camera button reads "Show where it is"; connected it reads Follow',()=>{
 for(const name of ['disconnected-asleep','disconnected-zombie','disconnected-never']){
  const html=render(h(SoulCardView,F[name]));
  assert.match(html,/<button class="soul-follow"[^>]*>.*Show where it is<\/button>/,name);
 }
 assert.match(text(render(h(SoulCardView,F.connected))),/Follow/);assert.doesNotMatch(render(h(SoulCardView,F.connected)),/Show where it is/);
 // it does what Follow does
 let followed=0;const camera={following:false,follow(){followed++;},stop(){}};
 const el=hooked(SoulCardView,{...F['disconnected-asleep'],camera})();
 const walk=n=>{if(!n||typeof n!=='object')return null;if(Array.isArray(n)){for(const c of n){const f=walk(c);if(f)return f;}return null;}
  if(n.type==='button'&&/soul-follow/.test(n.props?.className??''))return n;return walk(n.props?.children);};
 walk(el).props.onClick();assert.equal(followed,1);
});
