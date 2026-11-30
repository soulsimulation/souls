// #5618: what the client's own `carry set-down <crew>` and `carry leave <crew>` send for a crew, as lines of
// `<verb> <target>`. The client's carry module has no `walk:<x>,<z>`: that form is in its daemon.
import { pathToFileURL } from 'node:url';

const { carryIntents } = await import(pathToFileURL(process.argv[2]).href);
const [crew, ground] = process.argv.slice(3);
const ctx = { ns: 'eden', ground, kinds: {}, placeOf: () => null, kindOf: () => undefined, parentOf: () => null };
for (const act of ['set-down', 'leave']) {
  const out = carryIntents({ kind: 'carry', do: act, crew }, ctx);
  if (!Array.isArray(out) || out.length !== 1 || out[0].params) throw new Error(`carry ${act}: ${JSON.stringify(out)}`);
  console.log(`${out[0].verb} ${out[0].target}`);
}
