// #5796 test farm filming (job branch only, removed before the PR is ready): the stage 3 rehearsal hall (a lectern,
// two benches, the question stand), its facts exported with Eden's map so the stand is Eden's entry. Ada (pip) sits on
// a bench before the take; Bo (verdelis) walks 63 m from the stand, out of the point move's reach and sight. In the
// take, Ada posts a question from her bench (she points at the stand and stays seated), then Bo posts from afar and is
// refused. Writes only under <out>: the world, the seats, the clip, its sidecar and run.json.
//   node v2/lane-5796-film.mjs <out> <bodies catalogue>
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { rehearsalTemplate } from '../tools/playtest/conference/rehearse.mjs';
import { exportFacts } from '../tools/playtest/arena/new-engine/world.mjs';
import { startOldPage } from '../tools/playtest/arena/new-engine/old-page.mjs';
import { pairSeat } from '../tools/playtest/arena/new-engine/seat.mjs';
import { capture } from '../tools/launch-video/capture.mjs';
import { cameraShot } from '../tools/launch-video/scene.mjs';

const root = resolve(import.meta.dirname, '..');
const [out, bodies] = process.argv.slice(2).map((p) => resolve(p));
mkdirSync(out);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const log = (s) => console.error(`film: ${s}`);
const hall = rehearsalTemplate(JSON.parse(readFileSync(join(root, 'worlds/templates/eden-2026.json'), 'utf8')));
hall.constants.extent = 200; // room to walk Bo out of reach
const template = join(out, 'hall.json');
writeFileSync(template, JSON.stringify(hall));
const facts = await exportFacts(template, join(out, 'hall-facts.json'), join(root, 'content/worlds/eden/map.json'));
const run = { commands: [] };
const save = () => writeFileSync(join(out, 'run.json'), JSON.stringify(run, null, 1));
const world = await startOldPage({ template, facts, dir: join(out, 'world'), history: false, bodies, log });
const seats = {};
let code = 0;
try {
  const cli = async (id, ...words) => {
    const answer = await seats[id].cli(...words);
    run.commands.push({ at: run.t0 ? (Date.now() - run.t0) / 1000 : 'setup', soul: id, words, answer });
    save();
    return answer;
  };
  for (const [id, body] of [['ada', 'pip'], ['bo', 'verdelis']]) {
    seats[id] = await pairSeat({ world: world.world, dir: join(out, 'seats'), label: id });
    run[id] = (await seats[id].join()).body;
    await cli(id, 'wear', body);
  }
  const found = async (...words) => (await seats.ada.cli('find', ...words)).found.find((r) => !r.kind?.startsWith('souls:body')).id;
  const stand = await found('question'), bench = await found('audience-left'), lecture = await found('presentation-lectern');
  await cli('ada', 'act', `attend:${lecture}`, `seat=${bench}/left`, '--wait');
  await cli('bo', 'walk', '0,66', '--wait');
  run.before = { ada: (await seats.ada.cli('inspect', run.ada)).parent, bo: (await seats.bo.cli('inspect', run.bo)) };
  let beats = null;
  const play = () => {
    run.t0 = Date.now();
    beats = (async () => {
      await sleep(3000);
      await cli('bo', 'act', `post_question:${stand}`, 'words=Can you hear me back here?', '--wait');
      await sleep(3000);
      await cli('ada', 'act', `post_question:${stand}`, 'words=How do the parts fit together?', '--wait');
    })();
  };
  const seconds = 20;
  const shot = cameraShot({ fixed: { position: [-3.5, 2.6, -4.5], target: [1.2, 0.8, 1.6], fov: 50 } }, seconds, 16 / 9);
  const side = await capture({ url: world.page, out: join(out, '5796-seated-post.mp4'), seconds, size: '1280x720', hour: '12:00', shot, onPlay: play, log });
  await beats;
  run.after = { ada: (await seats.ada.cli('inspect', run.ada)).parent, adaBench: bench, bo: (await seats.bo.cli('inspect', run.bo)) };
  run.take = { gpu: side.gpu, pacing: side.pacing, blackFrames: side.blackFrames ?? null, streams: side.streams };
  save();
  console.log(JSON.stringify({ commands: run.commands.filter((c) => c.at !== 'setup' || c.words[0] === 'act' || c.words[0] === 'walk').map((c) => ({ at: c.at, soul: c.soul, words: c.words.slice(0, 2), answer: JSON.stringify(c.answer).slice(0, 400) })), before: run.before.ada, after: run.after.ada, bench, take: { gpu: side.gpu, fps: side.pacing?.fps, frameMs: side.pacing?.ms, blackFrames: side.blackFrames ?? null, video: side.streams?.find((s) => s.codec_type === 'video') } }, null, 1));
} catch (e) { code = 2; console.error(`failed: ${e.stack}`); save(); }
finally {
  for (const s of Object.values(seats)) await s.stop().catch(() => {});
  await world.stop();
}
process.exit(code);
