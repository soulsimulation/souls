// #5618: where the client's own `carry grip <thing> front|back` sends each Soul, from a snapshot on stdin.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const { carryIntents } = await import(pathToFileURL(process.argv[2]).href);
const s = JSON.parse(readFileSync(0, 'utf8'));
const ctx = {
  ns: 'eden', ground: s.ground, kinds: { [s.kind]: s.entry },
  placeOf: (id) => (id === s.thing ? { pos: s.pos, rot: s.rot } : null),
  kindOf: (id) => (id === s.thing ? s.kind : undefined),
  parentOf: (id) => (id === s.thing ? s.ground : null),
};
console.log(JSON.stringify(['front', 'back'].map((end) => {
  const out = carryIntents({ kind: 'carry', do: 'grip', thing: s.thing, end }, ctx);
  if (!Array.isArray(out)) throw new Error(`carry grip ${end}: ${JSON.stringify(out)}`);
  return out[0].params[1].map(Math.round);
})));
