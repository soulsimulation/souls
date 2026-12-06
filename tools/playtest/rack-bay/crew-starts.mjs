// Authored prejoin setup only. These ordinary Walks never run during measurement.
import {readFileSync, realpathSync} from 'node:fs';
import {resolve, join} from 'node:path';
import {createHash} from 'node:crypto';
import {localOutputPath} from './input-path.mjs';
import {completedIntent} from './build-case.mjs';

const FIXTURE='tools/playtest/rack-bay/fixtures/native-crew-starts.json';
export function readCrewStarts(root,file,count) {
  if(file==null)return null;
  try {
    const fixture=join(realpathSync(root),FIXTURE),requested=resolve(root,file);
    const path=requested===fixture && realpathSync(requested)===fixture ? fixture : localOutputPath(root,file);
    const bytes=readFileSync(path),stations=JSON.parse(bytes);
    if(!Array.isArray(stations)||stations.length!==count||!stations.every(at=>Array.isArray(at)&&at.length===3&&
      at.every(n=>typeof n==='number'&&Number.isFinite(n)&&Number.isSafeInteger(Math.round(n*1e6)))&&at[1]===0))throw Error();
    return {stations,bytes,sha256:createHash('sha256').update(bytes).digest('hex')};
  } catch {throw Error('crew starts require one finite ground-level XYZ station per participant in the authored fixture or guarded local JSON');}
}

const key=value=>Array.isArray(value)&&value[0] instanceof Uint8Array&&value.length===2
  ? `${Buffer.from(value[0]).toString('hex')}-${value[1]}`:null;
const integer=n=>(typeof n==='number'||typeof n==='bigint')&&Number.isSafeInteger(Number(n));
const zero=value=>Array.isArray(value)&&value.length===3&&value.every(n=>integer(n)&&Number(n)===0);
const vector=value=>Array.isArray(value)&&value.length===3&&value.every(integer)?value.map(Number):null;

// The page's render record omits support and velocity: read its complete public snapshot.
export function crewStation(records,body,ground,requested) {
  const record=Array.isArray(records)&&records.find(r=>r instanceof Map&&key(r.get(1))===body);
  if(!record||!String(record.get(2)).startsWith('souls:body')||key(record.get(3))!==ground||record.has(4))return null;
  const pose=record.get(7),motion=record.get(8),support=pose?.get(4),owner=motion?.get(4);
  // hash.rs emits field 8 only for Node::moved() (tree/mod.rs: "while it moves").
  // A complete public snapshot may therefore publish a supported pose with no active motion.
  // Preserve that distinction; never manufacture a missing velocity/owner sample.
  const resting=!record.has(8)||(motion instanceof Map&&zero(motion.get(2))&&zero(motion.get(3))&&
    (Number(owner?.get(1))===2||(Number(owner?.get(1))===3&&Number(owner.get(2)?.get(1))===1)));
  const at=vector(pose?.get(2)),requestedUm=requested.map(n=>Math.round(n*1e6));
  if(!at||Number(support?.get(1))!==1||key(support.get(2))!==ground||Number(support.get(3))!==0||
    !resting)return null;
  const residualUm=at.map((n,i)=>n-requestedUm[i]);
  // Ordinary Walk's existing 50 mm arrival qualification; this changes no movement threshold.
  if(residualUm.reduce((sum,n)=>sum+n*n,0)>50_000**2)return null;
  return {at:at.map(n=>n/1e6),atUm:at,requestedUm,residualUm,support:'ground-surface',stopped:true,
    motion:record.has(8)?'published-zero':'not-published'};
}

export async function positionCrew({seat,viewer,read,ground,row,station,ordinal,save}) {
  const requested=[row[0]+station[0],0,row[1]+station[2]];
  completedIntent(await seat.cli('walk',`${requested[0]},${requested[2]}`,'--wait'));
  let observed;
  if(!await viewer.until(()=>!!(observed=crewStation(read(),seat.info().body,ground,requested))))
    throw Error('crew start stopped ground-supported arrival not observed');
  const result={ordinal,relative:station,requested,observed};
  save(result);
  return result;
}
