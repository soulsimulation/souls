import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,mkdirSync,realpathSync,existsSync,rmSync,symlinkSync,unlinkSync} from 'node:fs';
import {join,dirname,resolve} from 'node:path';
import {execFileSync} from 'node:child_process';
import {REPO_ROOT} from '../../lib/paths.mjs';
test('short world alias stays ignored and removes only its owned link', async () => {
  const {localWorldAlias} = await import('./launch-local.mjs');
  mkdirSync(join(REPO_ROOT,'.local'),{recursive:true});
  const base=mkdtempSync(join(REPO_ROOT,'.local/alias-test-'));
  const data=join(base,'data');mkdirSync(data);
  const common=execFileSync('git',['rev-parse','--git-common-dir'],{cwd:REPO_ROOT,encoding:'utf8'}).trim();
  const shortRoot=dirname(realpathSync(resolve(REPO_ROOT,common)));
  if(Buffer.byteLength(join(shortRoot,'.local/rw-12345678'))>48){
    assert.throws(()=>localWorldAlias(REPO_ROOT,data,shortRoot),/short ignored-local/);
    rmSync(base,{recursive:true});return;
  }
  const alias=localWorldAlias(REPO_ROOT,data,shortRoot);
  assert.ok(Buffer.byteLength(alias.path)<=48);
  assert.equal(realpathSync(alias.path),data);
  alias.close();assert.equal(existsSync(alias.path),false);assert.equal(existsSync(data),true);
  const replaced=localWorldAlias(REPO_ROOT,data,shortRoot);
  unlinkSync(replaced.path);mkdirSync(replaced.path);
  replaced.close();assert.equal(existsSync(replaced.path),true);
  rmSync(replaced.path,{recursive:true});
  const rejected=join(base,'explicitly-long-rejected-alias-root');mkdirSync(rejected);
  assert.throws(()=>localWorldAlias(REPO_ROOT,data,rejected),/short ignored-local/);
  rmSync(base,{recursive:true});
});
