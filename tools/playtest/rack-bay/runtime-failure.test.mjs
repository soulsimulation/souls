import test from'node:test';import assert from'node:assert/strict';import{EventEmitter}from'node:events';
import * as entry from'./first-build.mjs';import * as creator from'./rack-bay.mjs';
import{assertPublishable}from'../../proof/publication.mjs';
test('first failure is recorded before cleanup and rethrown unchanged while every cleanup is attempted',async()=>{
 const first=Error('first failure'),later=Error('cleanup failure'),calls=[];
 await assert.rejects(entry.preserveBuildFailure(async()=>{throw first;},()=>[async()=>{calls.push('cleanup-one');throw later;},async()=>calls.push('cleanup-two')],(error,phase)=>calls.push([phase,error])),error=>error===first);
 assert.deepEqual(calls,[['run',first],'cleanup-one',['cleanup',later],'cleanup-two']);
});
test('successful work still fails on the first cleanup failure and attempts remaining cleanup',async()=>{
 const first=Error('cleanup failed'),calls=[];
 await assert.rejects(entry.preserveBuildFailure(async()=>7,()=>[async()=>{throw first;},async()=>calls.push('last')],()=>{}),error=>error===first);assert.deepEqual(calls,['last']);
 assert.equal(await entry.preserveBuildFailure(async()=>7,()=>[async()=>{}],()=>{}),7);
});
test('diagnostics retain only error category, approved exit fields and repository source location',()=>{
 const error=Object.assign(Error('token=secret-value http://private.invalid/pair --creator secret-value'),{code:'ENOENT',name:'Error',stdout:'secret-value',stderr:'secret-value',spawnargs:['secret-value'],childExit:{step:'creator-pair',operation:'pair',status:9,signal:null,stderrBytes:12,spawnCode:null}});
 error.stack='Error: secret-value\n    at fail (/repo/tools/playtest/rack-bay/build-runtime.mjs:77:8)\n    at remote (/elsewhere/private.js:1:1)';
 const diagnostic=entry.safeBuildFailure(error,{root:'/repo'}),text=JSON.stringify(diagnostic);assert.deepEqual(diagnostic,{name:'Error',code:'ENOENT',source:'tools/playtest/rack-bay/build-runtime.mjs:77:8',childExit:{step:'creator-pair',operation:'pair',status:9,signal:null,stderrBytes:12,spawnCode:null}});assert.doesNotMatch(text,/secret-value|\/repo|private\.invalid|spawnargs|stdout|stderr"/);assertPublishable(diagnostic);
});
const child=()=>{const p=new EventEmitter();p.stdout=new EventEmitter();p.stderr=new EventEmitter();return p;};
test('creator child nonzero exit preserves safe status without stdout, arguments or stderr contents',async()=>{
 const p=child(),run=creator.runCreatorNode(['private pairing value'],{spawnChild:()=>p,step:'creator-pair',operation:'pair'});p.stdout.emit('data','private stdout');p.stderr.emit('data','private stderr');p.emit('close',7,null);
 await assert.rejects(run,error=>{assert.deepEqual(error.childExit,{step:'creator-pair',operation:'pair',status:7,signal:null,stderrBytes:14,spawnCode:null});assert.doesNotMatch(JSON.stringify(error),/private/);assertPublishable(entry.safeBuildFailure(error));return true;});
});
test('creator child spawn errors are handled without exposing the spawn error payload',async()=>{
 const p=child(),run=creator.runCreatorNode(['private pairing value'],{spawnChild:()=>p,step:'creator-command'});p.emit('error',Object.assign(Error('private payload'),{code:'ENOENT',spawnargs:['private']}));
 await assert.rejects(run,error=>{assert.equal(error.childExit.spawnCode,'ENOENT');assert.doesNotMatch(JSON.stringify(error),/private/);return true;});
});
test('successful creator child returns its original stdout and drives pairing callback unchanged',async()=>{
 const p=child(),seen=[],run=creator.runCreatorNode([],{spawnChild:()=>p,step:'creator-command',onText:text=>seen.push(text)});p.stdout.emit('data','{"ok":true}');p.emit('close',0,null);assert.equal(await run,'{"ok":true}');assert.deepEqual(seen,['{"ok":true}']);
});
test('failure recording errors cannot mask the first failure or prevent cleanup',async()=>{
 const first=Error('original'),calls=[];await assert.rejects(entry.preserveBuildFailure(async()=>{throw first;},()=>[async()=>calls.push('cleanup')],()=>{throw Error('recording failed');}),error=>error===first);assert.deepEqual(calls,['cleanup']);
});
test('signal exits preserve safe exit metadata',async()=>{
 const p=child(),run=creator.runCreatorNode([],{spawnChild:()=>p});p.emit('close',null,'SIGTERM');await assert.rejects(run,error=>{assert.equal(error.childExit.status,null);assert.equal(error.childExit.signal,'SIGTERM');return true;});
});

test('unrecognized operation labels and diagnostic fields never copy command arguments into evidence',()=>{
 const diagnostic=entry.safeBuildFailure({name:'private value',code:'private value',childExit:{step:'private value',operation:'private value',status:7,signal:'private value',stderrBytes:3,spawnCode:'private value',stdout:'private value'}});assert.doesNotMatch(JSON.stringify(diagnostic),/private value/);assert.equal(diagnostic.childExit.operation,null);assertPublishable(diagnostic);
});

test('viewer wait retains the first viewer error as safe source and code, before every cleanup',async()=>{
 const first='Error: private payload https://example.invalid/resource-secret\n    at read (/repo/apps/web/src/v2-engine/source/worker.ts:526:7)',calls=[],recorded=[];
 const viewer={errors:[],async until(predicate,...options){assert.equal(options.length,0);this.errors.push(first,Error('later private payload'));return false;}};
 let original;
 await assert.rejects(entry.preserveBuildFailure(async()=>{try{await entry.waitForBuildViewer(viewer,()=>assert.fail('viewer already failed'),'creator placement missing from public stream');}catch(error){original=error;throw error;}},()=>[
  async()=>{calls.push('viewer');throw Error('cleanup private payload');},async()=>calls.push('world'),
 ],(error,phase)=>recorded.push({phase,...entry.safeBuildFailure(error,{root:'/repo'})})),error=>error===original);
 assert.deepEqual(calls,['viewer','world']);assert.equal(recorded[0].phase,'run');
 assert.deepEqual(recorded[0].viewerWait,{reason:'viewer-error',diagnostic:{code:null,source:'apps/web/src/v2-engine/source/worker.ts:526:7'}});
 assert.equal(recorded[1].phase,'cleanup');assert.doesNotMatch(JSON.stringify(recorded),/private payload|resource-secret|https:|\/repo|stack|message/);assertPublishable(recorded);
});
test('viewer wait deadline is distinct and retains no invented viewer diagnostic',async()=>{
 const predicate=()=>false;let calls=0;
 const viewer={errors:[],async until(got,...options){calls++;assert.equal(got,predicate);assert.equal(options.length,0);return false;}};
 await assert.rejects(entry.waitForBuildViewer(viewer,predicate,'creator placement missing from public stream'),error=>{
  assert.deepEqual(entry.safeBuildFailure(error).viewerWait,{reason:'deadline'});assertPublishable(entry.safeBuildFailure(error));return true;
 });assert.equal(calls,1);
});
test('viewer waits preserve successful results and thrown exceptions without retrying',async()=>{
 const predicate=()=>true;
 await entry.waitForBuildViewer({errors:[],async until(got){assert.equal(got,predicate);return true;}},predicate,'unused');
 const first=Error('original private payload');
 await assert.rejects(entry.waitForBuildViewer({errors:[],async until(){throw first;}},predicate,'unused'),error=>error===first);
});
test('viewer diagnostics allow only existing safe codes and sources and fixed wait reasons',()=>{
 const stack='Error: private payload\n    at read (/repo/tools/playtest/observer/new-engine/stream.mjs:99:4)';
 const diagnostic=entry.safeBuildFailure({viewerWait:{reason:'viewer-error',error:{code:'ENOENT',stack,message:'private payload',childExit:{status:9}}}},{root:'/repo'});
 assert.deepEqual(diagnostic.viewerWait,{reason:'viewer-error',diagnostic:{code:'ENOENT',source:'tools/playtest/observer/new-engine/stream.mjs:99:4'}});
 const unknown=entry.safeBuildFailure({viewerWait:{reason:'viewer-error',error:{code:'private payload',stack:'Error: private payload\n    at read (/elsewhere/private.js:1:1)'}}},{root:'/repo'});
 assert.deepEqual(unknown.viewerWait,{reason:'viewer-error',diagnostic:{code:null,source:null}});
 assert(!Object.hasOwn(entry.safeBuildFailure({viewerWait:{reason:'private payload',error:stack}}),'viewerWait'));
 assert.doesNotMatch(JSON.stringify([diagnostic,unknown]),/private payload|\/repo|\/elsewhere|stack|message|childExit/);assertPublishable([diagnostic,unknown]);
});
