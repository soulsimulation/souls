// Use the old page's existing live shot interface; this only supplies camera data.
import {readFileSync} from 'node:fs';
import {parseShotTrack} from '../../../apps/web/src/WorldShotTrack.ts';
import {localOutputPath} from './input-path.mjs';
import {sha256} from './focused-pin.mjs';

export function readFilmTrack(root, file) {
  if (file == null) return null;
  try {
    const bytes=readFileSync(localOutputPath(root,file)), shot=parseShotTrack(JSON.parse(bytes));
    const samples=shot?.track.samples;
    if (!shot?.live || !Number.isFinite(shot.seconds) || shot.aspect!==16/9 ||
        !Number.isFinite(shot.track.duration) || shot.track.duration<shot.seconds ||
        samples[0].t!==0 || samples.at(-1).t<shot.seconds ||
        !samples.every((p,i)=>Number.isFinite(p.t) && Math.abs(p.t-i/shot.track.hz)<1e-6 &&
          p.position.length===3 && p.target.length===3 && p.fov>0 && p.fov<180 && p.cut===false))
      throw Error('invalid track');
    return {shot,bytes,sha256:sha256(bytes)};
  } catch {throw Error('film camera track requires a complete continuous live souls-shot/1 file');}
}

export async function routeFilmTrack(page, track) {
  if (track) await page.route(url=>url.pathname==='/__rack/shot.json',route=>route.fulfill({
    contentType:'application/json',body:JSON.stringify(track.shot),
  }));
}

export async function startFilmTrack(page) {
  await page.waitForFunction(()=>window.__soulsShot?.live===true,undefined,{timeout:60_000});
  if (!await page.evaluate(()=>window.__soulsShot.play())) throw Error('film camera track did not start');
}
