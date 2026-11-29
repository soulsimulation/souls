// memory-bounds.sh sets the live values before it reloads systemd (29 Nov): a reload with an older runtime
// set-property file under /run would make that file's value the cap, under what the worlds hold.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const src = readFileSync(new URL('./memory-bounds.sh', import.meta.url), 'utf8');
const block = (name) => src.slice(src.indexOf(`  ${name})\n`), src.indexOf('    ;;', src.indexOf(`  ${name})\n`)));

test('apply sets the slice and the worlds live before it moves files aside and reloads', () => {
  const apply = block('apply');
  const slice = apply.indexOf('systemctl set-property --runtime souls.slice');
  const worlds = apply.indexOf('systemctl set-property --runtime "$unit"');
  const moveAside = apply.indexOf('rm -f "$CONTROL"/*.conf');
  const reload = apply.indexOf('systemctl daemon-reload');
  for (const at of [slice, worlds, moveAside, reload]) assert.ok(at > 0);
  assert.ok(slice < moveAside && worlds < moveAside && moveAside < reload);
  assert.ok(apply.indexOf('"$RUNCTL"/souls.slice.d') < slice, 'the runtime files are backed up first');
});

test('plan lists the steps in the order apply runs them', () => {
  const plan = block('plan');
  const order = ['would back up', 'would set live: souls.slice', 'would move aside', 'would systemctl daemon-reload'];
  const at = order.map((s) => plan.indexOf(s));
  assert.ok(at.every((i) => i > 0), JSON.stringify(at));
  assert.deepEqual([...at].sort((a, b) => a - b), at);
});
