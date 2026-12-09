import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {defaultCommand} from './children.mjs';

test('worlds receive the controller CLI path and no legacy CLI path (#1754)',()=>{
 const dir=mkdtempSync(join(tmpdir(),'souls-controller-child-'));
 const current=join(dir,'eden.mjs');writeFileSync(current,'// current');
 const o={soulControllerCliFile:current,publicOrigin:'https://sim.example.test',auth:{envFile:join(dir,'unused-env-file'),registryPath:join(dir,'unused-registry')}};
 const world={slug:'mars',dataDir:dir};
 const command=defaultCommand(world,5968,o);
 assert.equal(command.env.EDGE_CLI_FILE,undefined);assert.equal(command.env.EDGE_CONTROLLER_CLI_FILE,current);
 const absent=defaultCommand(world,5968,{...o,soulControllerCliFile:join(dir,'missing.mjs')});
 assert.equal(absent.env.EDGE_CONTROLLER_CLI_FILE,undefined);assert.equal(absent.env.EDGE_CLI_FILE,undefined);
});
