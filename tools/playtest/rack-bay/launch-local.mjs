import {execFileSync} from 'node:child_process';
import {randomBytes} from 'node:crypto';
import {mkdirSync,realpathSync,symlinkSync,lstatSync,unlinkSync} from 'node:fs';
import {dirname,join,resolve} from 'node:path';
import {localOutputPath} from './input-path.mjs';
// startWorld uses a temporary alias above 48 bytes. Supply our own owned link
// below that limit, in this repository's ignored storage, before calling it.
export function localWorldAlias(root, data, aliasRoot, child = '') {
  const common=execFileSync('git',['rev-parse','--git-common-dir'],{cwd:root,encoding:'utf8'}).trim();
  const repository=dirname(realpathSync(resolve(root,common)));
  aliasRoot??=repository;
  const target=localOutputPath(root,data);
  mkdirSync(target,{recursive:true});
  const path=join(aliasRoot,'.local',`rw-${randomBytes(4).toString('hex')}`);
  if(Buffer.byteLength(join(path,child))>48 || realpathSync(aliasRoot)!==repository)
    throw Error('no short ignored-local world alias available');
  localOutputPath(repository,path);
  symlinkSync(target,path);
  const owned=lstatSync(path);
  const close=()=>{
    try {const now=lstatSync(path);if(now.ino===owned.ino && now.dev===owned.dev && now.isSymbolicLink())unlinkSync(path);}
    catch(e){if(e.code!=='ENOENT')throw e;}
  };
  if(realpathSync(path)!==target){close();throw Error('world alias target mismatch');}
  return {path,close};
}
