// T6 of #5269: `help <activity>` prints the how-to of an activity's kind from its entry, as the world serves it
// (`<home>/kinds/`). Proved on the lecture and the rack bay, from the repository's own entries. No world, no daemon.

import { strict as assert } from 'node:assert';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { help } from '../cli/souls.mjs';

const repo = join(dirname(fileURLToPath(import.meta.url)), '../../../..');
const ENTRIES = ['gathering/lecture', 'hall/lecture', 'construction/rack_bay', 'construction/rack_beam', 'construction/rack_upright'];

/** A home whose kinds folder holds those entries, written as the daemon writes them (`<kind, : as .>.json`). */
function homeWithEntries() {
  const home = mkdtempSync(join(tmpdir(), 'souls-help-'));
  mkdirSync(join(home, 'kinds'));
  for (const e of ENTRIES) {
    const kind = JSON.parse(readFileSync(join(repo, 'content/kinds', `${e}.json`), 'utf8')).kind;
    copyFileSync(join(repo, 'content/kinds', `${e}.json`), join(home, 'kinds', `${kind.replaceAll(':', '.')}.json`));
  }
  return home;
}

test('help lecture: the lecture\'s card, its how-to with the acts of its steps, its places and who sends each act', () => {
  const home = homeWithEntries();
  try {
    const h = help(home, null, 'lecture');
    assert.equal(h.ok, true);
    assert.equal(h.howto[0].kind, 'eden:lecture', 'the kind named exactly comes first');
    assert.equal(h.howto[1].kind, 'eden:hall_lecture', 'then a kind whose name holds the word');
    const [l, hall] = h.howto;
    assert.equal(l.what, 'A lecture: one Soul speaks from the lectern while others sit and listen.');
    assert.deepEqual(l.how, ['Begin the lecture with its topic, speak, then finish it. (act begin:<id> topic=<text>, then act finish:<id>)']);
    assert.deepEqual(l.places, ['speaker: one', 'listener: up to 120', 'lectern: where one stands']);
    assert.deepEqual(l.acts, ['act begin:<id> topic=<text>   anyone', 'act attend:<id>   anyone', 'act finish:<id>   the speaker']);
    assert.equal(l.find, 'find lecture');
    assert.deepEqual(hall.how, ['Take the lectern, show your slides on the screen one after another as you speak (a title, then a few short lines, each after a |), then step down: that ends it and clears the screen. (act take_the_lectern:<id>, then act show_slide:<id> slide=<text>, then act step_down:<id>)']);
    assert.ok(!hall.acts.some((a) => a.startsWith('act lapse')), 'a form only the world sends is no act of a Soul\'s');
    assert.deepEqual(help(home, null, 'hall lecture').howto.map((x) => x.kind), ['eden:hall_lecture']);
    assert.deepEqual(help(home, null, 'talk').howto.map((x) => x.kind), ['eden:hall_lecture', 'eden:lecture'], 'by a synonym on its card');
  } finally { rmSync(home, { recursive: true, force: true }); }
});

test('help rack bay: the bay\'s card and each slot with what fits it; help build and help carry are as they were', () => {
  const home = homeWithEntries();
  try {
    const h = help(home, null, 'rack bay');
    assert.deepEqual(h.howto.map((x) => x.kind), ['mars:rack_bay']);
    assert.deepEqual(h.howto[0], {
      kind: 'mars:rack_bay',
      what: 'A rack bay: two frames 2.9 m apart, four beams between, each seated by a crew.',
      how: [JSON.parse(readFileSync(join(repo, 'content/kinds/construction/rack_bay.json'), 'utf8')).text.howto_build],
      slots: ['upright_a: takes rack upright', 'upright_b: takes rack upright', 'beam_high_l: takes rack beam', 'beam_high_r: takes rack beam', 'beam_low_l: takes rack beam', 'beam_low_r: takes rack beam'],
      find: 'find rack bay',
    });
    assert.match(h.howto[0].how[0], /^Six build it: two carry each frame/, '#5377: the bay says how it is built');
    assert.deepEqual(help(home, null, 'rack_bay').howto[0].kind, 'mars:rack_bay');
    assert.ok(help(home, null, 'build').steps, 'a topic word keeps its topic');
    assert.ok(help(home, null, 'carry').commands);
    assert.throws(() => help(home, null, 'nothing like it'), (e) => e.code === 'help-topics' && /help <activity>/.test(e.message));
    assert.throws(() => help(join(home, 'nowhere'), null, 'lecture'), { code: 'help-topics' }, 'a home holding no entries');
  } finally { rmSync(home, { recursive: true, force: true }); }
});
