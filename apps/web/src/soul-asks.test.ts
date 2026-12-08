// #6518 A1: the three asks under an owner's empty message box.
import test from 'node:test';
import assert from 'node:assert/strict';
import type {Body} from './soul-state.ts';
// soul-state.ts reaches the page's world path through agent-presence.ts, which reads `location` when it loads
Object.assign(globalThis,{location:{origin:'https://example.test',pathname:'/',search:'',hash:''}});
const {ASK_LOOK,ASK_TRY,ASK_WALK,awakeOthers,soulAsks}=await import('./soul-asks.ts');

const awake:Body={state:'awake',doing:null,since:1},idle:Body={state:'idle',doing:'sitting',since:1},asleep:Body={state:'asleep',doing:null,since:1},zombie:Body={state:'zombie',doing:null,since:1};

test('A1: with another awake Soul the second ask names it; with none it is the walk ask',()=>{
 assert.deepEqual(soulAsks({others:[{name:'Wren'},{name:'Ada'}]}),[ASK_LOOK,'Go and say hello to Wren.',ASK_TRY]);
 assert.deepEqual(soulAsks({others:[]}),[ASK_LOOK,ASK_WALK,ASK_TRY]);
 assert.equal(ASK_WALK,'Walk somewhere new and tell me what you find.');
 assert.equal(ASK_LOOK,'Look around and tell me what you can do here.');
 assert.equal(ASK_TRY,'Find something you can use and try it.');
 // a blank or control-character name is no name; a long one is clipped
 assert.deepEqual(soulAsks({others:[{name:'  \u0007 '},{name:'Ada'}]})[1],'Go and say hello to Ada.');
 assert.ok(soulAsks({others:[{name:'x'.repeat(300)}]})[1].length<=80+'Go and say hello to .'.length);
});

test('A1: no ask names a thing or a place: only a Soul\'s name is ever filled in',()=>{
 const things=['bench','the pond','chair','seat','table','piano','the commons','bandstand','cottage'];
 for(const others of [[],[{name:'Wren'}]])for(const ask of soulAsks({others})){
  const rest=ask.replace('Wren','');
  for(const t of things)assert.ok(!rest.toLowerCase().includes(t),`${ask} names ${t}`);
 }
 // the fixed texts carry no name at all: three constants, one slot
 assert.equal(soulAsks({others:[{name:'Wren'}]}).filter(a=>a.includes('Wren')).length,1);
});

test('awakeOthers: awake and idle count, asleep, zombie and unknown do not, self never; nearest first by the replica place',()=>{
 const souls=[{id:'me',name:'Mickey',entityId:'h_me'},{id:'far',name:'Far',entityId:'h_far'},{id:'near',name:'Near',entityId:'h_near'},
  {id:'sleep',name:'Sleepy',entityId:'h_sleep'},{id:'zed',name:'Zed',entityId:'h_zed'},{id:'who',name:'Who',entityId:'h_who'},{id:'own',name:'Own',entityId:'h_own',body:{state:'idle',doing:null,since:2}}];
 const bodies=new Map<string,Body>([['me',awake],['far',awake],['near',idle],['sleep',asleep],['zed',zombie]]);
 const pos:Record<string,[number,number,number]>={h_me:[0,0,0],h_far:[50,0,0],h_near:[3,9,4],h_sleep:[1,0,0],h_zed:[1,0,0],h_own:[20,0,0]};
 assert.deepEqual(awakeOthers('me',souls,bodies,s=>pos[s.entityId!]).map(s=>s.name),['Near','Own','Far']);
 // no place for this Soul: the list's own order
 assert.deepEqual(awakeOthers('me',souls,bodies,()=>null).map(s=>s.name),['Far','Near','Own']);
 assert.deepEqual(awakeOthers('me',[souls[0]],bodies,()=>null),[]);
});
