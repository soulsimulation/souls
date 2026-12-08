// C2 (Gene 2026-10-26): name plates hang under the body, just outside the selection ring; no leader line; the packing
// solver only moves a plate sideways or down, never up over its body, at most 180 px. A seated body's plate sits over
// its head (24 Nov) and moves only sideways or up.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile,mkdtemp} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {createRequire} from 'node:module';
import {build} from 'esbuild';
const here=new URL('.',import.meta.url).pathname,outfile=join(await mkdtemp(join(tmpdir(),'souls-world-labels-')),'labels.cjs');
await build({entryPoints:[join(here,'WorldLabels.ts')],outfile,bundle:true,format:'cjs',platform:'node',logLevel:'silent'});
const {placeWorldLabels,plateAnchor,seatedPlate,nameTag,DOING_DISPLAY,DOING_LINES}=createRequire(import.meta.url)(outfile);
const area={left:0,top:0,width:390,height:700,aspect:390/700};
const box=(id,x,y,o={})=>({id,x,y,width:80,height:18,selected:false,...o});
const overlap=(a,b)=>a.x<b.x+b.width&&a.x+a.width>b.x&&a.y<b.y+b.height&&a.y+a.height>b.y;
// a little seeded generator: crowds of plates at random spots
const rng=(seed=>()=>((seed=Math.imul(seed^seed>>>15,1|seed)+0x6d2b79f5|0)>>>0)/2**32)(7);

test('solver: a free plate stays at its anchor',()=>{
 const r=placeWorldLabels([box('a',100,300)],area);assert.deepEqual(r.get('a'),{dx:0,dy:0});
});
test('solver: two Souls standing together get plates that do not overlap, the second below or beside, never above',()=>{
 const r=placeWorldLabels([box('a',100,300),box('b',104,302)],area),a=r.get('a'),b=r.get('b');
 assert.deepEqual(a,{dx:0,dy:0});assert.ok(b&&b.dy>=0);
 assert.ok(!overlap({x:100+a.dx,y:300+a.dy,width:80,height:18},{x:104+b.dx,y:302+b.dy,width:80,height:18}));
});
test('solver never returns a negative dy, nor an offset beyond 180 px, nor overlapping plates (random crowds)',()=>{
 for(let round=0;round<300;round++){
  const n=2+Math.floor(rng()*12),boxes=[];
  for(let i=0;i<n;i++)boxes.push(box(`s${i}`,rng()*360-20,rng()*720-10,{width:40+rng()*120,selected:i===0&&rng()<.5,previous:rng()<.3?{dx:rng()*80-40,dy:rng()*80-40}:undefined}));
  const r=placeWorldLabels(boxes,area),rects=[];
  for(const [id,o] of r){const b=boxes.find(x=>x.id===id);
   assert.ok(o.dy>=0,`round ${round} ${id}: dy ${o.dy}`);assert.ok(Math.hypot(o.dx,o.dy)<=180);
   const rect={x:b.x+o.dx,y:b.y+o.dy,width:b.width,height:b.height};
   assert.ok(rect.x>=0&&rect.y>=0&&rect.x+rect.width<=390&&rect.y+rect.height<=700);
   for(const q of rects)assert.ok(!overlap(rect,q),`round ${round}: overlap`);rects.push(rect);}
 }
});
test('solver: a free plate goes back under its body; a crowded one keeps its previous lane',()=>{
 assert.deepEqual(placeWorldLabels([box('a',100,300,{previous:{dx:-35,dy:0}})],area).get('a'),{dx:0,dy:0});
 const r=placeWorldLabels([box('a',100,300),box('b',104,302,{previous:{dx:90,dy:0}})],area);assert.deepEqual(r.get('b'),{dx:90,dy:0});
});
test('solver: a stale upward placement is dropped for a downward one',()=>{
 const r=placeWorldLabels([box('a',100,300,{previous:{dx:0,dy:-30}})],area);assert.deepEqual(r.get('a'),{dx:0,dy:0});
});
test('solver: a plate whose anchor (its top centre) is off screen stays hidden; one near the bottom edge is never pushed up',()=>{
 assert.equal(placeWorldLabels([box('a',100,-5)],area).has('a'),false);
 assert.equal(placeWorldLabels([box('a',100,690)],area).has('a'),false);
 assert.deepEqual(placeWorldLabels([box('a',-30,300)],area).get('a'),{dx:30,dy:0},'sideways onto the screen is fine');
});
test('seatedPlate: a seated body\'s plate over its head, from the seat\'s height; any other body\'s under it (24 Nov)',()=>{
 assert.equal(seatedPlate('sit',0.45),1.55);
 assert.ok(Math.abs(seatedPlate('sit',0.6)-1.7)<1e-9,'a higher seat, a higher plate');
 assert.equal(seatedPlate('sit',undefined),1.55,'no recorded seat height: a bench\'s');
 for(const bad of [0,-1,3,NaN,'0.5'])assert.equal(seatedPlate('sit',bad),1.55);
 for(const a of ['idle','walk','lie','sleep',undefined])assert.equal(seatedPlate(a,0.45),null,`${a}: under the body`);
});
test('solver: two Souls seated side by side each keep their plate over their own head; a crowded one goes up or aside, never down onto its body',()=>{
 // a plate over a head: x,y is its top left, its anchor its bottom centre (y + height)
 const up=(id,x,bottom,o={})=>box(id,x,bottom-18,{up:true,...o});
 assert.deepEqual(placeWorldLabels([up('a',100,300)],area).get('a'),{dx:0,dy:0},'a free plate stays over its head');
 const apart=placeWorldLabels([up('a',60,300,{selected:true}),up('b',150,310)],area);
 assert.deepEqual([apart.get('a'),apart.get('b')],[{dx:0,dy:0},{dx:0,dy:0}],'heads apart: each plate over its own');
 const r=placeWorldLabels([up('a',100,300,{selected:true}),up('b',104,304)],area),b=r.get('b');
 assert.ok(b&&b.dy<=0,JSON.stringify(b));
 assert.ok(!overlap({x:100,y:282,width:80,height:18},{x:104+b.dx,y:286+b.dy,width:80,height:18}));
 assert.deepEqual(placeWorldLabels([up('a',100,300,{previous:{dx:0,dy:24}})],area).get('a'),{dx:0,dy:0},'a stale downward placement is dropped');
 assert.equal(placeWorldLabels([up('a',100,720)],area).has('a'),false,'its anchor (its bottom) off screen: hidden');
});
test('plateAnchor: the ground point moved toward the eye by the ring radius, height unchanged',()=>{
 const p=plateAnchor([10,2,5],{x:10,z:25},{x:0,z:1},0.64);
 assert.deepEqual(p.map(v=>+v.toFixed(6)),[10,2,5.64]);
 const q=plateAnchor([0,0,0],{x:3,z:4},{x:0,z:1},1);assert.deepEqual(q.map(v=>+v.toFixed(6)),[0.6,0,0.8]);
 // eye straight above: the camera's screen-down on the ground decides
 assert.deepEqual(plateAnchor([1,0,1],{x:1,z:1},{x:-2,z:0},0.5),[0.5,0,1]);
 // a lying sleeper's anchor is still its ground point (no head lift)
 assert.equal(plateAnchor([4,0.3,4],{x:4,z:10},{x:0,z:1},0.64)[1],0.3);
 assert.deepEqual(plateAnchor([1,2,3],{x:1,z:3},{x:0,z:0},0.64),[1,2,3],'degenerate: the ground point itself');
});
test('name tag has no leader line: name, doing, card, channel chip only',()=>{
 const make=tag=>({tagName:tag.toUpperCase(),style:{},dataset:{},className:'',children:[],append(...c){this.children.push(...c);}});
 const {el}=nameTag({createElement:make});
 assert.equal(el.className,'world-name-tag');assert.deepEqual(el.children.map(c=>c.tagName),['B','DIV','DIV','DIV']);
 for(const c of el.children)assert.doesNotMatch(c.style.cssText??'',/width:1px|transform-origin/);
});
test('LiveWorld hangs the plate below its anchor and reads the radius from the drawn ring',async()=>{
 const src=await readFile(join(here,'LiveWorld.tsx'),'utf8');
 assert.match(src,/obj\.center\.set\(0\.5, 0\)/);assert.match(src,/seatedPlate\(at\.entities\[soul\.entityId\]\?\.activity/);assert.match(src,/l\.obj\.center\.set\(0\.5, 1\)/);assert.match(src,/ring\.geometry\.parameters\.outerRadius/);
 // #7054: the anchor is the drawn body's place (WorldTagAnchor.ts tagPlace), the world's point only while none is drawn
 assert.doesNotMatch(src,/leader/);assert.match(src,/plateAnchor\(tag\.plateGround, eye, down, ringR\)/);
});
test('#1645: the doing line wraps within a max width and stops at two lines with an ellipsis',()=>{
 const make=tag=>({tagName:tag.toUpperCase(),style:{},dataset:{},className:'',children:[],append(...c){this.children.push(...c);}});
 const {line}=nameTag({createElement:make}),css=line.style.cssText;
 assert.equal(DOING_LINES,2);assert.equal(DOING_DISPLAY,'-webkit-box');
 assert.match(css,/-webkit-line-clamp:2/);assert.match(css,/-webkit-box-orient:vertical/);assert.match(css,/overflow:hidden/);
 assert.match(css,/white-space:normal/);assert.match(css,/max-width:\d+px/);assert.match(css,/display:none/,'hidden until LiveWorld shows it');
});
test('#1645: a hovered Soul shows its doing on its tag, and the hover bubble never repeats it',async()=>{
 const live=await readFile(join(here,'LiveWorld.tsx'),'utf8'),hover=await readFile(join(here,'WorldHover.ts'),'utf8');
 assert.match(live,/const hovered = hover\.hoveredSoul === soul\.id/);
 assert.match(live,/\|\|hovered\) \? DOING_DISPLAY : 'none'/,'the line is shown with the clamp display, never an empty display');
 assert.doesNotMatch(live,/l\.line\.style\.display = [^;]*\? '' :/);
 assert.match(hover,/if\(t\.kind==='soul'\)\{this\.tooltip\.hidden=true;return;\}/,'a Soul gets the ring, not a tooltip');
 assert.match(hover,/get hoveredSoul\(\)/);
});
