import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { existsSync, mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { syncBuiltinESMExports } from 'node:module';
import { ROOT, catalog } from './run.mjs';
import { multiPolicy, prepareMultiDirectors, prepareMultiWake, recordMultiStart, recordMultiResult, multiEvidence, speechCursor, closeMultiDirectors } from './multi.mjs';

function fixture() {
  mkdirSync(join(ROOT, '.local/away'), {recursive:true});
  const out = mkdtempSync(join(ROOT, '.local/away/multi-test-'));
  const client = join(out, 'client.mjs'), skill = join(out, 'guide.md');
  writeFileSync(client, 'console.log(JSON.stringify({home:process.env.SOULS_HOME,turn:process.env.SOULS_AWAY_TURN_ID??null,args:process.argv.slice(2)}));');
  writeFileSync(skill, 'Public guide fixture.');
  const sha = file => createHash('sha256').update(readFileSync(file)).digest('hex');
  const homes = ['owner-one','owner-two','owner-3','owner-4','owner-5'];
  const seats = Array.from({length:21}, (_,i) => ({home:join(out, homes[Math.floor(i/5)], '.souls'), soul:`s_fixture${i}`, info:()=>({body:`body-${i}`,soul:`s_fixture${i}`}), label:`Name ${i}`}));
  const f = { seats, capacity:{requestedSouls:21,pairedSouls:21,publicSouls:21}, f:{revision:'a'.repeat(40),pkg:out,hashes:{servedClient:sha(client),servedSkill:sha(skill)}} };
  const options = {fixture:f,out,client,skill,scene:catalog.scenes.find(s=>s.id==='five-souls'),model:'gpt-6.1-terra'};
  return {out,f,options,cleanup:()=>rmSync(out,{recursive:true,force:true})};
}

const request = (owner, id) => ({schema:'away-bridge-request/1',source:'integrated-dispatcher',revision:'a'.repeat(40),requestId:id,home:owner.home,model:'gpt-6.1-terra',effort:'high',requestedAt:100,expiresAt:10000,prompt:'Actual dispatcher prompt.',authority:{SOULS_AWAY_TURN_ID:'real-turn',SOULS_AWAY_GENERATION:'real-generation'}});

test('multi-director opt-in rejects wrong scenes, population and model before setup', () => {
  assert.throws(()=>multiPolicy({scene:'dinner-talk',souls:21,model:'gpt-6.1-terra'}));
  assert.throws(()=>multiPolicy({scene:'five-souls',souls:8,model:'gpt-6.1-terra'}));
  assert.throws(()=>multiPolicy({scene:'five-souls',souls:21,model:'gpt-6.1-sol'}));
  assert.doesNotThrow(()=>multiPolicy({scene:'five-souls',souls:21,model:'gpt-6.1-terra'}));
});

test('three exact home actors isolate wrapper homes, queues and command scopes', async () => {
  const f=fixture();
  try {
    const multi=prepareMultiDirectors(f.options);
    assert.equal(multi.owners.length,3); assert.equal(multi.inactive.length,6);
    assert.equal(new Set(multi.owners.map(o=>o.commandScope)).size,3);
    assert.equal(new Set(multi.owners.map(o=>o.queue)).size,3);
    for(const owner of multi.owners){
      const answer=JSON.parse(execFileSync(process.execPath,[join(owner.actor.folder,'eden.mjs'),'status'],{cwd:owner.actor.folder,encoding:'utf8'}));
      assert.equal(answer.home,owner.home); assert.equal(answer.turn,null);
      assert.equal(owner.ownerAsk,f.options.scene.ownerAsk);
      assert.equal(JSON.parse(readFileSync(join(owner.bridgeBin,'bridge.json'))).home,owner.home);
    }
    await closeMultiDirectors(multi);
    for(const owner of multi.owners)assert.throws(()=>execFileSync(process.execPath,[join(owner.actor.folder,'eden.mjs'),'status'],{cwd:owner.actor.folder,stdio:'pipe'}));
    const mixed=fixture();
    try {mixed.f.seats[6].home=mixed.f.seats[0].home; assert.throws(()=>prepareMultiDirectors(mixed.options));}
    finally{mixed.cleanup();}
  } finally {f.cleanup();}
});

test('wake actor requires its exact home request and immutable matching authority', () => {
  const f=fixture();
  try {
    const multi=prepareMultiDirectors(f.options), owner=multi.owners[1], id='11111111-1111-4111-8111-111111111111';
    mkdirSync(owner.queue,{recursive:true});
    const file=join(owner.queue,`${id}.request.json`), row=request(owner,id);
    writeFileSync(file,JSON.stringify({...row,home:multi.owners[0].home}));
    assert.throws(()=>prepareMultiWake({multi,ownerIndex:1,requestId:id,now:200}));
    writeFileSync(file,JSON.stringify({...row,authority:{}}));
    assert.throws(()=>prepareMultiWake({multi,ownerIndex:1,requestId:id,now:200}));
    writeFileSync(file,JSON.stringify({...row,expiresAt:199}));
    assert.throws(()=>prepareMultiWake({multi,ownerIndex:1,requestId:id,now:200}));
    writeFileSync(file,JSON.stringify(row));
    const wake=prepareMultiWake({multi,ownerIndex:1,requestId:id,now:200});
    const answer=JSON.parse(execFileSync(process.execPath,[join(wake.actor.folder,'eden.mjs'),'status'],{cwd:wake.actor.folder,encoding:'utf8'}));
    assert.equal(answer.home,owner.home);assert.equal(answer.turn,'real-turn');
    assert.throws(()=>prepareMultiWake({multi,ownerIndex:1,requestId:id,now:200}));
    recordMultiStart({multi,ownerIndex:1,initialOwnerAskAt:100,now:200});
    const result={home:owner.home,actor:'wake-director',actorFolder:wake.actor.folder,model:multi.model,effort:'high',phase:'wake',requestId:id,status:'completed',startedAt:250,endedAt:300};
    assert.throws(()=>recordMultiResult({multi,ownerIndex:1,result:{...result,actorFolder:multi.owners[0].actor.folder},now:400}));
    recordMultiResult({multi,ownerIndex:1,result,now:400});
    assert.equal(JSON.parse(readFileSync(join(owner.queue,`${id}.response.json`))).requestId,id);
    assert.equal(existsSync(join(multi.owners[0].queue,`${id}.response.json`)),false);
  } finally {f.cleanup();}
});

test('per-owner starts and execution evidence retain slot delay and observed overlap', () => {
  const f=fixture();
  try {
    const multi=prepareMultiDirectors(f.options);
    for(let i=0;i<3;i++)recordMultiStart({multi,ownerIndex:i,initialOwnerAskAt:100+i*10,now:200});
    assert.throws(()=>recordMultiStart({multi,ownerIndex:0,initialOwnerAskAt:150,now:200}));
    for(let i=0;i<3;i++)recordMultiResult({multi,ownerIndex:i,result:{home:multi.owners[i].home,actor:`director-${i}`,actorFolder:multi.owners[i].actor.folder,model:multi.model,effort:'high',phase:'setup',status:'completed',startedAt:200+i*10,endedAt:300+i*10},now:400});
    const result=multiEvidence({multi,speech:[],executions:multi.owners.map(o=>JSON.parse(readFileSync(join(o.folder,'executions.jsonl'),'utf8')))});
    assert.equal(result.executionOverlap.length,3);
    assert.equal(result.owners[0].deadline,300100);
    assert.equal(result.owners[0].executions[0].slotDelayMs,100);
    assert.equal(result.owners[0].completedWakeTurns,0);
  } finally {f.cleanup();}
});

test('speech collector preserves identical repeated utterances and all fifteen identities', () => {
  const f=fixture();
  try {
    const multi=prepareMultiDirectors(f.options), cursor=speechCursor(), rows=multi.owners.flatMap(o=>o.souls.map(s=>({speaker:s.body,words:s.name,at:99})));
    assert.equal(cursor.take(rows).length,15);assert.equal(cursor.take(rows).length,0);
    rows.push({...rows[0]},{speaker:'body-20',words:'unasked',at:100});
    const tail=cursor.take(rows);assert.equal(tail.length,2);
    const evidence=multiEvidence({multi,speech:rows,executions:[]});
    assert.equal(evidence.owners[0].souls[0].ownNameUtterances,2);
    assert.equal(evidence.inactiveSpeech.length,1);
    assert.throws(()=>cursor.take([]),/retention/);
  } finally {f.cleanup();}
});

function wakeFixture() {
  const f=fixture(),multi=prepareMultiDirectors(f.options),owner=multi.owners[0],id='22222222-2222-4222-8222-222222222222';
  mkdirSync(owner.queue,{recursive:true});
  writeFileSync(join(owner.queue,`${id}.request.json`),JSON.stringify(request(owner,id)));
  const wake=prepareMultiWake({multi,ownerIndex:0,requestId:id,now:200});
  recordMultiStart({multi,ownerIndex:0,initialOwnerAskAt:100,now:200});
  const result={home:owner.home,actor:'actual-terminal-director',actorFolder:wake.actor.folder,model:multi.model,effort:'high',phase:'wake',requestId:id,status:'completed',startedAt:250,endedAt:300};
  return {...f,multi,owner,id,result,response:join(owner.queue,`${id}.response.json`)};
}

test('bridge response is invisible until complete JSON publication', () => {
  const f=wakeFixture(),original=fs.writeFileSync,observed=[];
  try {
    fs.writeFileSync=(file,data,options)=>{
      if(String(file).startsWith(f.response)) {
        original(file,String(data).slice(0,10),options);
        observed.push(execFileSync(process.execPath,['-e',"const fs=require('node:fs'),f=process.argv[1];if(!fs.existsSync(f))process.stdout.write('absent');else{try{JSON.parse(fs.readFileSync(f,'utf8'));process.stdout.write('complete')}catch{process.stdout.write('partial')}}",f.response],{encoding:'utf8'}));
        return original(file,data,{...options,flag:'w'});
      }
      return original(file,data,options);
    };
    syncBuiltinESMExports();
    recordMultiResult({multi:f.multi,ownerIndex:0,result:f.result,now:400});
    assert.deepEqual(observed,['absent'],'the actual bridge reader must never see a partial final response');
    assert.equal(JSON.parse(readFileSync(f.response)).actor,f.result.actor);
  } finally {fs.writeFileSync=original;syncBuiltinESMExports();f.cleanup();}
});

test('a competing final response cannot be overwritten during atomic publication', () => {
  const f=wakeFixture(),original=fs.linkSync,competing=JSON.stringify({requestId:f.id,actor:'earlier-complete-response'});
  try {
    fs.linkSync=(from,to)=>{if(to===f.response)writeFileSync(to,competing,{flag:'wx'});return original(from,to);};
    syncBuiltinESMExports();
    const row=recordMultiResult({multi:f.multi,ownerIndex:0,result:f.result,now:400});
    assert.equal(readFileSync(f.response,'utf8'),competing);
    assert.equal(row.responsePublished,false);
    assert.equal(JSON.parse(readFileSync(join(f.owner.folder,'executions.jsonl'))).actor,f.result.actor);
  } finally {fs.linkSync=original;syncBuiltinESMExports();f.cleanup();}
});

for(const inactive of ['expired','cancelled','answered'])test(`actual terminal history survives an ${inactive} wake request without answering it`,()=>{
  const f=wakeFixture();
  try {
    const now=inactive==='expired'?11000:400;
    const result={...f.result,status:inactive==='cancelled'?'cancelled':inactive==='expired'?'failed':'completed',endedAt:now-10};
    let previous;
    if(inactive==='cancelled')writeFileSync(join(f.owner.queue,`${f.id}.cancelled.json`),JSON.stringify({requestId:f.id}));
    if(inactive==='answered'){previous=JSON.stringify({requestId:f.id,actor:'already-answered'});writeFileSync(f.response,previous);}
    const row=recordMultiResult({multi:f.multi,ownerIndex:0,result,now});
    assert.equal(row.status,result.status);assert.equal(row.endedAt,result.endedAt);assert.equal(row.responsePublished,false);
    assert.equal(JSON.parse(readFileSync(join(f.owner.folder,'executions.jsonl'))).status,result.status);
    if(previous)assert.equal(readFileSync(f.response,'utf8'),previous);else assert.equal(existsSync(f.response),false);
    assert.throws(()=>recordMultiResult({multi:f.multi,ownerIndex:0,result,now}),'the same terminal execution is not counted twice');
  } finally {f.cleanup();}
});

test('multi-owner casts take either ordinary director, Terra (historical) or Claude Sonnet, and no comparison model', () => {
  assert.doesNotThrow(()=>multiPolicy({scene:'five-souls',souls:21,model:'claude-sonnet'}));
  assert.throws(()=>multiPolicy({scene:'five-souls',souls:21,model:'claude-opus'}));
});
