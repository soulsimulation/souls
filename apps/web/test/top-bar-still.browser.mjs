#!/usr/bin/env node
// #7518: the world page's top bar holds still when the camera changes its word. The camera button said "Broadcast",
// then "Free" a few seconds after load, got narrower, and every control after it (camera menu, sound, search, God,
// New Soul) moved 35 px left under the pointer. The real ViewerFrame (its camera chip) in the top bar's own markup and
// styles (Shell.tsx, world-chrome.css), in a real browser, desktop and phone: no control moves more than 2 px when the
// camera goes Broadcast -> Free -> Broadcast. Stub page, no server, no world.
// Run from the repo root: node apps/web/test/top-bar-still.browser.mjs
import {createRequire} from 'node:module';
import {mkdirSync,writeFileSync,existsSync} from 'node:fs';
import assert from 'node:assert/strict';
const root=process.cwd(),run=root+'/.e2e/runs/top-bar-still-'+new Date().toISOString().replaceAll(':','-');mkdirSync(run,{recursive:true});
const require=createRequire(new URL('../../../apps/web/package.json',import.meta.url)),{build}=require('esbuild'),{chromium}=require('@playwright/test');
const MOVE_PX=2;
const entry=`import {createRoot} from 'react-dom/client';import {useState} from 'react';import {ViewerFrame} from './ViewerFrame.tsx';import './world-chrome.css';
const base={shownTick:12000,loading:false,presentation:'live',playback:'live',cameraMode:'broadcast',selection:{soulId:null,entityId:null}};
function App(){const [mode,setMode]=useState('broadcast');const [status,setStatus]=useState(null);const [camera,setCamera]=useState(null);window.__mode=setMode;
 return <div className="human-world" style={{position:'relative',height:'100vh',background:'linear-gradient(#8fb08a,#4d6e4a)'}}>
  <header className="world-hud slim">
   <div className="hud-left"><div className="hud-status" ref={setStatus}/><div className="hud-camera-row"><div className="hud-camera-slot" ref={setCamera}/></div>
    <button type="button" className="audio-toggle" data-control="sound">Sound</button><div className="hud-explore-group"><button type="button" data-control="search">Explore</button></div></div>
   <div className="hud-actions"><button type="button" data-control="god">God</button><button type="button" className="bring-agent-open" data-control="newsoul">New Soul</button></div>
  </header>
  <ViewerFrame handle={{}} state={{...base,cameraMode:mode}} dt={0.1} navigationOpen={false} onNavigationChange={()=>{}} worldTime="Sat · 6:12 am" slots={{status,camera}}/>
 </div>;}
createRoot(document.getElementById('app')).render(<App/>);`;
const out=await build({absWorkingDir:root,stdin:{contents:entry,resolveDir:root+'/apps/web/src',loader:'tsx',sourcefile:'bar.tsx'},bundle:true,format:'esm',platform:'browser',write:false,jsx:'automatic',loader:{'.css':'css','.png':'dataurl','.svg':'dataurl','.webp':'dataurl','.jpg':'dataurl','.woff2':'dataurl'},outdir:run+'/b',define:{'process.env.NODE_ENV':'"development"','import.meta.env':'{}'},logLevel:'error'});
const js=out.outputFiles.find(f=>f.path.endsWith('.js')).contents,css=out.outputFiles.filter(f=>f.path.endsWith('.css')).map(f=>Buffer.from(f.contents).toString()).join('\n');
if(existsSync(root+'/.e2e/browsers'))process.env.PLAYWRIGHT_BROWSERS_PATH=root+'/.e2e/browsers';
const browser=await chromium.launch({channel:'chromium',headless:true});
const serve=async page=>{await page.route('**/*',r=>{const u=r.request().url();if(u.endsWith('/a.js'))return r.fulfill({contentType:'text/javascript',body:Buffer.from(js)});if(u.endsWith('/a.css'))return r.fulfill({contentType:'text/css',body:':root{--bg:#fafaf7;--fg:#1b1b18;--dim:#77776f;--line:#d8d8cf;--panel:#fff;--accent:#0b6e4f;--glass:rgba(255,255,255,.7);--glass-line:rgba(0,0,0,.12);--sa-t:0px;--sa-l:0px;--sa-r:0px;--sa-b:0px}\n'+css});return r.fulfill({contentType:'text/html',body:'<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><link rel=stylesheet href=/a.css><body style="margin:0"><div id=app></div><script type=module src=/a.js></script>'});});await page.goto('http://127.0.0.1:4962/');await page.waitForSelector('.hud-camera-slot .camera-main');};
// every control in the bar: the camera button, its menu, and what follows it
const boxes=page=>page.evaluate(()=>Object.fromEntries([['camera','.camera-main'],['camera-menu','.camera-menu .navbar-menu-trigger'],['sound','[data-control=sound]'],['search','[data-control=search]'],['god','[data-control=god]'],['newsoul','[data-control=newsoul]']].map(([k,s])=>{const r=document.querySelector(s).getBoundingClientRect();return [k,{x:Math.round(r.left*10)/10,right:Math.round(r.right*10)/10,y:Math.round(r.top*10)/10}];})));
const label=page=>page.evaluate(()=>document.querySelector('.camera-main').textContent.trim());
const summary={};
for(const [name,view] of [['desktop',{viewport:{width:1440,height:900}}],['phone',{viewport:{width:390,height:844},isMobile:true,hasTouch:true}]]){
 const page=await browser.newPage(view);await serve(page);
 const steps=[];
 for(const mode of ['broadcast','manual','broadcast']){await page.evaluate(m=>window.__mode(m),mode);await page.waitForTimeout(150);steps.push({mode,label:await label(page),at:await boxes(page)});}
 await page.screenshot({path:`${run}/${name}.png`});await page.close();
 assert.deepEqual(steps.map(s=>s.label),['Broadcast','Free','Broadcast'],`${name}: the button says the camera`);
 const moved={};for(const k of Object.keys(steps[0].at)){const most=Math.max(...steps.map(s=>Math.max(Math.abs(s.at[k].x-steps[0].at[k].x),Math.abs(s.at[k].y-steps[0].at[k].y))));moved[k]=most;}
 summary[name]={moved,steps};
 for(const [k,px] of Object.entries(moved))assert.ok(px<=MOVE_PX,`${name}: ${k} moved ${px} px when the camera's word changed (at most ${MOVE_PX}) ${JSON.stringify(steps.map(s=>s.at[k]))}`);
}
await browser.close();writeFileSync(run+'/summary.json',JSON.stringify(summary,null,1));
console.log('top bar still:',Object.entries(summary).map(([n,s])=>`${n} ${Object.entries(s.moved).map(([k,v])=>`${k} ${v}px`).join(', ')}`).join(' | '));
