// WIP, never merged: films one fake-mind conference rehearsal (#5716 follow-up) with the camera reel's take
// (tools/camera-reel/take.mjs): one headless Chromium page on the rehearsal's world, following the Presenter, opened
// before the first walk onto the lectern and stopped after the run. The captured frames are joined at their own capture
// times (real speed, uncut) into one mp4. Writes only under <out> and the rehearsal's own <run> folder.
//   node tools/playtest/conference/conf-s3-film.mjs --run <fresh folder> --out <folder>
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { rehearse } from './rehearse.mjs';
import { openTake } from '../../camera-reel/take.mjs';
import { variantUrl } from '../../camera-reel/reel.mjs';

const arg = (k) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : null; };
const run = resolve(arg('--run')), out = resolve(arg('--out'));
mkdirSync(out, { recursive: true });
const say = (...a) => console.log(new Date().toISOString(), ...a);
let take = null, follow = null;

process.on('unhandledRejection', async (e) => { console.error(e); await take?.kill(); process.exit(1); });
try { await rehearse({
  directory: run,
  holdMs: 4000,
  onReady: async ({ page }) => {
    // the Presenter's Soul id from its own status row in this run's report (keys listed, values not printed)
    const rows = JSON.parse(readFileSync(join(run, 'rehearsal-private.json'), 'utf8')).rows;
    const status = rows.find((r) => r.person === 'Presenter' && r.status)?.status ?? {};
    say('status keys', Object.keys(status).join(','));
    follow = status.soul ?? status.soulId ?? null;
    const url = variantUrl(page, { query: 'camera-log=1' }, follow);
    say('following', follow ? 'the Presenter' : 'nobody (no Soul id in its status)');
    take = openTake({ url, name: 'conference', dir: out, viewport: 'desktop', follow });
    await take.ready;
    say('take capturing');
  },
}); } catch (e) { console.error(e); await take?.kill(); process.exit(1); }
say('rehearsal complete');
const meta = await take.stop();
say('frames', meta.frames.length, 'gl', JSON.stringify(meta.gl));

// real speed: each captured frame shown until the next one was captured; the clip ends 3 s after the run's last
// answer (the world is stopped after that), and starts at the first captured frame
const endAt = JSON.parse(readFileSync(join(run, 'cast.json'), 'utf8')).endMs + 3000;
const fr = meta.frames.filter((f) => f.at <= endAt), lines = ['ffconcat version 1.0'];
for (let i = 0; i < fr.length; i++) {
  const d = i + 1 < fr.length ? (fr[i + 1].at - fr[i].at) / 1000 : 0.04;
  lines.push(`file '${join(out, 'conference.frames', fr[i].f)}'`, `duration ${d.toFixed(6)}`);
}
lines.push(`file '${join(out, 'conference.frames', fr.at(-1).f)}'`);
writeFileSync(join(out, 'conference.ffconcat'), lines.join('\n') + '\n');
const clip = join(out, 'conference-rehearsal.mp4');
execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'concat', '-safe', '0', '-i', join(out, 'conference.ffconcat'),
  '-vf', 'fps=25,scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=1', '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-preset', 'veryfast',
  '-crf', '26', '-movflags', '+faststart', '-an', clip], { stdio: ['ignore', 'inherit', 'inherit'] });
const seconds = (fr.at(-1).at - fr[0].at) / 1000;
const gaps = fr.slice(1).map((f, i) => f.at - fr[i].at).sort((a, b) => a - b);
writeFileSync(join(out, 'film.json'), JSON.stringify({ frames: fr.length, seconds, gapMs: { median: gaps[gaps.length >> 1], p95: gaps[Math.floor(gaps.length * 0.95)], max: gaps.at(-1) }, gl: meta.gl, followed: follow ? 'Presenter' : null }, null, 2));
say('clip written', seconds.toFixed(1), 's', JSON.stringify({ median: gaps[gaps.length >> 1], p95: gaps[Math.floor(gaps.length * 0.95)], max: gaps.at(-1) }));
process.exit(0);
