import test from 'node:test';import assert from 'node:assert/strict';
import {explorePresence,orderedExploreSouls} from './explore-data.ts';
// The producer's roster and depart message, recorded once from the old server's fading rule (#6404; see the fixture's `source`):
// beamRoster from rows active (green), fading (35 min idle) and departed (70 min idle) with the beam on (LINK: the old SIM_BEAM).
import recorded from './fixtures/fade-roster.json' with {type:'json'};
const producer=()=>({roster:()=>structuredClone(recorded.beamRoster)});
test('actual public fade producer omits green; Explore normalizes authoritative snapshot into active-first/fading/away',()=>{const ids=['active','fading','departed'];const roster=producer().roster();assert.deepEqual(roster.map(s=>s.soulId),['fading','departed']);const map=explorePresence([{kind:'fade.roster',souls:roster}],ids);assert.equal(explorePresence([{kind:'fade.roster',souls:roster},{kind:'fade.roster',souls:roster}],new Set(ids).keys()).get('active'),'active');assert.deepEqual([...map],[['active','active'],['fading','fading'],['departed','departed']]);const souls=new Map(ids.map(id=>[id,{id,name:id,description:''}]));assert.deepEqual(orderedExploreSouls(souls as never,map).map(s=>s.id),ids);});
test('absent or malformed snapshot stays unknown; valid empty snapshot and subsequent removal/reclaim preserve server semantics',()=>{assert.equal(explorePresence([],['a']).has('a'),false);assert.equal(explorePresence([{kind:'fade.roster',souls:[{soulId:'a',colour:'made-up'}]}],['a']).has('a'),false);assert.equal(explorePresence([{kind:'fade.roster',souls:[]}],['a']).get('a'),'active');assert.equal(explorePresence([{kind:'fade.roster',souls:[]},{kind:'fade',soulId:'a',change:'removed',colour:'gone'}],['a']).get('a'),'departed');assert.equal(explorePresence([{kind:'fade.roster',souls:[{soulId:'a',colour:'gone'}]},{kind:'fade',soulId:'a',change:'reclaimed',colour:'green'}],['a']).get('a'),'active');assert.equal(explorePresence([{kind:'fade.roster',souls:[{soulId:'departed',colour:'gone'}]}],['new-active','departed']).get('new-active'),'active');});
// 3.2 walk: "Longrun Ada · Away" stayed in Eden 2026's Explore after she travelled home. A Soul gone to another world is
// marked `away` by the producer (roster and the depart message) and drops off Explore; a resident who merely faded stays.
test('a Soul that travelled to another world drops off Explore; a faded resident stays listed as away',()=>{
 // recorded: rows home and ada 70 min idle and gone, bo green; ada and cy away; the beam off
 const roster=structuredClone(recorded.travelRoster);assert.deepEqual(roster.map(r=>[r.soulId,(r as {away?:boolean}).away??null]),[['home',null],['ada',true]]);
 const ids=['home','ada','bo'],souls=new Map(ids.map(id=>[id,{id,entityId:'e-'+id,name:id,description:''}as any]));
 const map=explorePresence([{kind:'fade.roster',souls:roster}],ids);assert.equal(map.get('ada'),'travelled');assert.equal(map.get('home'),'departed');
 assert.deepEqual(orderedExploreSouls(souls,map).map(s=>s.id),['bo','home']);
 // the live depart message (travel's beam-up) carries `away` too; coming back (reclaimed) lists the Soul again
 // recorded: cy green, then depart('cy','You leave Eden 2026 for Mars.'); the spectator message it sent
 const msg=structuredClone(recorded.depart);assert.equal(msg?.away,true);
 souls.set('cy',{id:'cy',entityId:'e-cy',name:'cy',description:''}as any);const live=explorePresence([{kind:'fade.roster',souls:roster},msg],[...ids,'cy']);
 assert.ok(!orderedExploreSouls(souls,live).some(s=>s.id==='cy'));
 assert.ok(orderedExploreSouls(souls,explorePresence([{kind:'fade.roster',souls:roster},msg,{kind:'fade',soulId:'cy',colour:'green',change:'reclaimed'}],[...ids,'cy'])).some(s=>s.id==='cy'));
});
