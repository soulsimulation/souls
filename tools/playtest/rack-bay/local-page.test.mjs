import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,existsSync,rmSync,mkdirSync} from 'node:fs';
import {join,dirname,resolve} from 'node:path';
import {realpathSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {REPO_ROOT} from '../../lib/paths.mjs';
test('every page launch pins web and native artifacts and cleans its local alias',async()=>{
  const {startLocalPage}=await import('./local-page.mjs');
  mkdirSync(join(REPO_ROOT,'.local'),{recursive:true});
  const dir=mkdtempSync(join(REPO_ROOT,'.local/page-options-'));
  let called,stopped=false;
  const pin={checkout:dir,check(){}};
  const launch=async options=>{called=options;return {world:{dir:join(options.dir,'world')},stop:async()=>{stopped=true;}};};
  const common=execFileSync('git',['rev-parse','--git-common-dir'],{cwd:REPO_ROOT,encoding:'utf8'}).trim();
  const repository=dirname(realpathSync(resolve(REPO_ROOT,common)));
  if(Buffer.byteLength(join(repository,'.local/rw-12345678/world'))>48){
    await assert.rejects(startLocalPage({root:REPO_ROOT,dir,pin,artifacts:{pinnedArtifacts:true}},launch),/short ignored-local/);
    assert.equal(called,undefined);rmSync(dir,{recursive:true});return;
  }
  const run=await startLocalPage({root:REPO_ROOT,dir,pin,artifacts:{bin:'pinned-bin',pkg:'pinned-pkg',pinnedArtifacts:true}},launch);
  assert.equal(called.pinnedArtifacts,true);assert.equal(called.checkout,dir);
  assert.equal(called.bin,'pinned-bin');assert.equal(called.pkg,'pinned-pkg');
  assert.equal(called.marsWeb,join(dir,'mars/viewer/dist/client'));
  assert.ok(Buffer.byteLength(join(called.dir,'world'))<=48);
  assert.equal(run.world.dir,join(dir,'world'));
  await run.stop();assert.equal(stopped,true);assert.equal(existsSync(called.dir),false);
  await assert.rejects(startLocalPage({root:REPO_ROOT,dir,artifacts:{}},launch),/complete artifact pin/);
  rmSync(dir,{recursive:true});
});
