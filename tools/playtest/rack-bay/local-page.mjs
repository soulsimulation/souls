import {join} from 'node:path';
import {startOldPage} from '../arena/new-engine/old-page.mjs';
import {localWorldAlias} from './launch-local.mjs';
import {localOutputPath} from './input-path.mjs';
// Caller-side guard: shared launchers remain untouched and never choose builds
// or an external temporary alias for these runs.
export async function startLocalPage({root,dir,pin,artifacts,...options},launch=startOldPage) {
  if(!pin?.checkout || typeof pin.check!=='function' || !artifacts?.pinnedArtifacts)
    throw Error('complete artifact pin required for page startup');
  pin.check();
  dir=localOutputPath(root,dir);
  const alias=localWorldAlias(root,dir,undefined,'world');
  try {
    const run=await launch({...options,...artifacts,dir:alias.path,checkout:pin.checkout,
      marsWeb:join(pin.checkout,'mars/viewer/dist/client'),pinnedArtifacts:true});
    run.world.dir=join(dir,'world');
    const stop=run.stop;
    run.stop=async()=>{try{await stop();}finally{alias.close();}};
    return run;
  } catch(error) {alias.close();throw error;}
}
