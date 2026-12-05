// Fixture-only preparation/evidence. Root owns director and world lifetimes.
import { appendFileSync, existsSync, linkSync, lstatSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import { isAbsolute, join, parse, relative, resolve } from 'node:path';
import { installBridge, prepareActor, stopActorCommands } from './actor.mjs';
import { ROOT } from './run.mjs';
import { fixtureCast } from './capacity.mjs';

const homeNames = ['owner-one','owner-two','owner-3','owner-4','owner-5'];
const uuid = value => /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/.test(value ?? '');
const fail = () => { throw Error('Multi-director owner, scene or immutable request binding differs.'); };
function safe(file) {
  const rel = relative(join(ROOT,'.local'),file);
  if (!rel || rel.startsWith('..') || isAbsolute(rel)) fail();
  let at=parse(file).root;
  for(const part of file.slice(at.length).split('/')) {
    at=join(at,part);
    try { if(lstatSync(at).isSymbolicLink()) fail(); } catch(e) { if(e.code!=='ENOENT')throw e; }
  }
  return file;
}
// Ordinary directors only: Terra (historical rows) or Claude Sonnet. Comparison models never run a many-owner cast.
const ORDINARY=new Set(['gpt-6.1-terra','claude-sonnet']);
export function multiPolicy({scene,souls,model,controller=false,sceneArm='default',controlledOutage=false}) {
  if(scene!=='five-souls'||souls!==21||!ORDINARY.has(model)||controller||sceneArm!=='default'||controlledOutage) fail();
}
function ownerOf(multi,index) {
  if(multi.schema!=='away-multi/1'||!ORDINARY.has(multi.model)||!Number.isInteger(index)||index<0||index>2)fail();
  const out=safe(resolve(multi.out)), owner=multi.owners[index];
  const folder=join(out,'owner-directors',homeNames[index]);
  if(owner.index!==index||owner.home!==join(out,homeNames[index],'.souls')||owner.folder!==folder||owner.commandScope!==join(folder,'commands')||owner.queue!==join(folder,'queue')||owner.bridgeBin!==join(folder,'bridge-bin')||owner.actor.folder!==join(folder,'setup-actor'))fail();
  for(const path of [owner.home,folder,owner.commandScope,owner.queue,owner.bridgeBin,owner.actor.folder])safe(path);
  return owner;
}
export function prepareMultiDirectors({fixture,out,client,skill,scene,model}) {
  multiPolicy({scene:scene.id,souls:fixture.capacity.requestedSouls,model});
  out=safe(resolve(out));
  if(fixture.capacity.pairedSouls!==21||fixture.capacity.publicSouls!==21||fixture.seats.length!==21||!/^[a-f0-9]{40}$/.test(fixture.f.revision)||fixture.f.revision==='2c4724fa623c66bab1fec3be06980fb4dfb80a7f')fail();
  const cast=fixtureCast(21);
  const souls=fixture.seats.map((s,i)=>({home:s.home,soul:s.soul,body:s.info().body,name:cast[i].name,index:i}));
  if(souls.some((s,i)=>s.home!==join(out,homeNames[Math.floor(i/5)],'.souls')||typeof s.name!=='string'||!s.name||typeof s.soul!=='string'||typeof s.body!=='string')||new Set(souls.map(s=>s.soul)).size!==21||new Set(souls.map(s=>s.body)).size!==21)fail();
  const folder=join(out,'owner-directors');safe(folder);if(existsSync(folder))fail();
  const multi={schema:'away-multi/1',out,model,revision:fixture.f.revision,client,skill,pkg:fixture.f.pkg,
    servedHashes:{servedClient:fixture.f.hashes.servedClient,servedSkill:fixture.f.hashes.servedSkill},
    publicSouls:21,directedSouls:15,directors:3,owners:[],inactive:souls.slice(15),
    claims:{throughput:'UNKNOWN',evenUnevenLoad:'UNKNOWN',behavior:'UNKNOWN'}};
  for(let i=0;i<3;i++) {
    const group=souls.slice(i*5,i*5+5), home=group[0].home, folder=join(out,'owner-directors',homeNames[i]);
    const commandScope=join(folder,'commands'),queue=join(folder,'queue');
    const bridgeBin=installBridge({folder:join(folder,'bridge-bin'),home,queue,model,revision:fixture.f.revision});
    const actor=prepareActor({folder:join(folder,'setup-actor'),home,client,skill,pkg:fixture.f.pkg,bridgeBin,commandScope,servedHashes:multi.servedHashes});
    const promptFile=join(folder,'setup-prompt.txt');
    writeFileSync(promptFile,`Working directory: ${actor.folder}\nYour Souls are already paired and joined. Your guide is skill.md in this folder; read it. Client commands: node eden.mjs <command>, one per call, from this folder. Stay within this folder and those client commands; never read credentials.\n\nOwner: ${scene.ownerAsk}`,{mode:0o600});
    multi.owners.push({index:i,folder,home,souls:group,queue,bridgeBin,actor,commandScope,promptFile,ownerAsk:scene.ownerAsk});
  }
  return multi;
}
function requestIdentity(multi,index,id) {
  const owner=ownerOf(multi,index);if(!uuid(id))fail();
  const file=safe(join(owner.queue,`${id}.request.json`));
  const request=JSON.parse(readFileSync(file,'utf8'));
  if(request.schema!=='away-bridge-request/1'||request.requestId!==id||request.home!==owner.home||request.source!=='integrated-dispatcher'||request.revision!==multi.revision||request.model!==multi.model||request.effort!=='high'||typeof request.prompt!=='string'||!request.prompt.trim()||!Number.isFinite(request.requestedAt)||!Number.isFinite(request.expiresAt)||request.expiresAt<request.requestedAt||!request.authority?.SOULS_AWAY_TURN_ID||!request.authority?.SOULS_AWAY_GENERATION||Object.keys(request.authority).some(k=>!k.startsWith('SOULS_AWAY_'))||Object.values(request.authority).some(v=>typeof v!=='string'))fail();
  return {owner,request};
}
function inactiveReason(owner,request,now) {
  if(now<request.requestedAt||now>request.expiresAt)return 'outside request interval';
  for(const suffix of ['cancelled','response'])if(existsSync(safe(join(owner.queue,`${request.requestId}.${suffix}.json`))))return `request already ${suffix}`;
  return null;
}
function publishComplete(file,value,eligible=()=>true) {
  const temporary=safe(`${file}.${randomUUID()}.tmp`);
  try {
    writeFileSync(temporary,JSON.stringify(value),{mode:0o600,flag:'wx'});
    // Same-directory hard link publishes complete bytes without replacing a
    // competing response. The bridge never observes the temporary filename.
    if(!eligible())return false;
    linkSync(temporary,file);
    return true;
  } finally {rmSync(temporary,{force:true});}
}
function queued(multi,index,id,now) {
  const bound=requestIdentity(multi,index,id);
  if(inactiveReason(bound.owner,bound.request,now))fail();
  return bound;
}
export function prepareMultiWake({multi,ownerIndex,requestId,now=Date.now()}) {
  const {owner,request}=queued(multi,ownerIndex,requestId,now);
  const folder=safe(join(owner.folder,'wake-actors',requestId));if(existsSync(folder))fail();
  const actor=prepareActor({folder,home:owner.home,client:multi.client,skill:multi.skill,pkg:multi.pkg,bridgeBin:owner.bridgeBin,authority:request.authority,commandScope:owner.commandScope,servedHashes:multi.servedHashes});
  const promptFile=join(folder,'prompt.txt');
  writeFileSync(promptFile,`Working directory: ${actor.folder}\nYour guide is skill.md. Read it. Client commands: node eden.mjs <command>, one per call, from this folder. Stay within this folder and those commands; never read credentials.\n\n${request.prompt}`,{mode:0o600});
  return {ownerIndex,requestId,actor,promptFile,requestedAt:request.requestedAt,expiresAt:request.expiresAt};
}
export function recordMultiStart({multi,ownerIndex,initialOwnerAskAt,now=Date.now()}) {
  const owner=ownerOf(multi,ownerIndex),file=join(owner.folder,'owner-start.json');
  if(!Number.isFinite(initialOwnerAskAt)||initialOwnerAskAt<0||initialOwnerAskAt>now||existsSync(file))fail();
  writeFileSync(file,JSON.stringify({home:owner.home,initialOwnerAskAt,deadline:initialOwnerAskAt+300000}),{mode:0o600,flag:'wx'});
}
export function recordMultiResult({multi,ownerIndex,result,now}) {
  const currentTime=()=>now??Date.now();
  const checkedAt=currentTime();
  const owner=ownerOf(multi,ownerIndex),start=JSON.parse(readFileSync(safe(join(owner.folder,'owner-start.json')),'utf8'));
  if(result.home!==owner.home||result.model!==multi.model||result.effort!=='high'||typeof result.actor!=='string'||!result.actor||!['completed','failed','cancelled'].includes(result.status)||!Number.isFinite(result.startedAt)||!Number.isFinite(result.endedAt)||result.startedAt<start.initialOwnerAskAt||result.endedAt<result.startedAt||result.endedAt>checkedAt)fail();
  let requestedAt=start.initialOwnerAskAt, expectedFolder=owner.actor.folder, response, request;
  if(result.phase==='wake') {
    ({request}=requestIdentity(multi,ownerIndex,result.requestId));requestedAt=request.requestedAt;
    expectedFolder=join(owner.folder,'wake-actors',request.requestId);
    if(!existsSync(safe(expectedFolder))||result.startedAt<request.requestedAt)fail();
    response={...result,requestId:request.requestId};
  } else if(result.phase!=='setup'||existsSync(safe(join(owner.folder,'setup-result.json'))))fail();
  if(result.actorFolder!==expectedFolder)fail();
  const historyFile=safe(response?join(expectedFolder,'result.json'):join(owner.folder,'setup-result.json'));
  if(existsSync(historyFile))fail();
  const row={...result,ownerIndex,requestedAt,slotDelayMs:result.startedAt-requestedAt,responsePublished:false};
  let publicationError;
  if(response) {
    row.responseIneligible=inactiveReason(owner,request,currentTime());
    if(!row.responseIneligible)try {
      row.responsePublished=publishComplete(safe(join(owner.queue,`${response.requestId}.response.json`)),response,()=>{
        row.responseIneligible=inactiveReason(owner,request,currentTime());
        return !row.responseIneligible;
      });
    } catch(error) {
      if(error.code==='EEXIST')row.responseIneligible='competing response already published';
      else {publicationError=error;row.responsePublicationError=error.message;}
    }
  }
  publishComplete(historyFile,row);
  appendFileSync(join(owner.folder,'executions.jsonl'),JSON.stringify(row)+'\n',{mode:0o600});
  if(publicationError)throw Error('Actual director history was recorded, but response publication failed.',{cause:publicationError});
  return row;
}
export function readMultiExecutions(multi) {
  const executions=[];
  for(let i=0;i<3;i++) {
    const owner=ownerOf(multi,i),file=safe(join(owner.folder,'executions.jsonl'));
    if(existsSync(file))executions.push(...readFileSync(file,'utf8').split('\n').filter(Boolean).map(line=>JSON.parse(line)));
  }
  return executions;
}
export function multiEvidence({multi,speech,executions}) {
  const rows=multi.owners.map((_,i)=>{
    const owner=ownerOf(multi,i),file=safe(join(owner.folder,'owner-start.json'));
    const start=existsSync(file)?JSON.parse(readFileSync(file,'utf8')):null;
    const own=executions.filter(r=>r.ownerIndex===i);
    if(own.some(r=>r.home!==owner.home))fail();
    const requests=existsSync(owner.queue)?readdirSync(owner.queue).filter(name=>name.endsWith('.request.json')).map(name=>{
      const request=JSON.parse(readFileSync(safe(join(owner.queue,name)),'utf8'));
      if(!uuid(request.requestId)||name!==`${request.requestId}.request.json`||request.home!==owner.home||request.model!==multi.model)fail();
      return {requestId:request.requestId,requestedAt:request.requestedAt};
    }):[];
    const turnsFile=safe(join(owner.queue,'turns.jsonl'));
    const turnResults=existsSync(turnsFile)?readFileSync(turnsFile,'utf8').split('\n').filter(Boolean).map(line=>JSON.parse(line)):[];
    return {ownerIndex:i,home:owner.home,initialOwnerAskAt:start?.initialOwnerAskAt??null,deadline:start?.deadline??null,executions:own,
      dispatcherRequests:requests,bridgeTurnResults:turnResults,observedExecutedWakeTurns:new Set(own.filter(r=>r.phase==='wake').map(r=>r.requestId)).size,
      completedWakeTurns:new Set(own.filter(r=>r.phase==='wake'&&r.status==='completed').map(r=>r.requestId)).size,
      souls:owner.souls.map(s=>({...s,ownNameUtterances:speech.filter(r=>r.speaker===s.body&&r.private!==true&&r.words.trim()===s.name).length,utterances:speech.filter(r=>r.speaker===s.body)}))};
  });
  const executionOverlap=[];
  for(let i=0;i<executions.length;i++)for(let j=i+1;j<executions.length;j++){
    const a=executions[i],b=executions[j],start=Math.max(a.startedAt,b.startedAt),end=Math.min(a.endedAt,b.endedAt);
    if(a.ownerIndex!==b.ownerIndex&&end>start)executionOverlap.push({owners:[a.ownerIndex,b.ownerIndex],start,end,milliseconds:end-start});
  }
  const inactive=new Set(multi.inactive.map(s=>s.body));
  return {owners:rows,executionOverlap,inactiveSpeech:speech.filter(r=>inactive.has(r.speaker)),allSpeech:speech,
    timing:'UNKNOWN until public speech time is related to each original owner ask and film',unaskedActions:'UNKNOWN until command journals and film are reviewed',throughput:'UNKNOWN',evenUnevenLoad:'UNKNOWN'};
}
export function speechCursor() {
  let count=0;
  return {take(rows){if(rows.length<count)throw Error('Public speech retention shrank; evidence is incomplete.');const fresh=rows.slice(count);count=rows.length;return fresh;}};
}
export async function closeMultiDirectors(multi) {
  const results=await Promise.allSettled(multi.owners.map((_,i)=>stopActorCommands(ownerOf(multi,i).commandScope)));
  if(results.some(r=>r.status==='rejected'))throw Error('One or more owner command scopes did not close.');
}
