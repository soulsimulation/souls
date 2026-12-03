import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,mkdirSync,realpathSync,existsSync,rmSync,symlinkSync} from 'node:fs';
import {join} from 'node:path';
import {REPO_ROOT} from '../../lib/paths.mjs';
test('short world alias stays ignored and removes only its owned link', async () => {
  const {localWorldAlias} = await import('./launch-local.mjs');
  const base=mkdtempSync(join(REPO_ROOT,'.local/alias-test-'));
  const data=join(base,'data');mkdirSync(data);
  const shortRoot=realpathSync(join(REPO_ROOT,'../..'));
  const alias=localWorldAlias(REPO_ROOT,data,shortRoot);
  assert.ok(Buffer.byteLength(alias.path)<=48);
  assert.equal(realpathSync(alias.path),data);
  alias.close();assert.equal(existsSync(alias.path),false);assert.equal(existsSync(data),true);
  assert.throws(()=>localWorldAlias(REPO_ROOT,data,REPO_ROOT),/short ignored-local/);
  rmSync(base,{recursive:true});
});
