// #5239 bench (WIP, removed before the PR is ready): prints one short line for each result.json in the folder given,
// and the mean of each arm's repeats. Reads only.
//   node summarize.mjs <job output folder>
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const out = process.argv[2];
for (const name of readdirSync(out).sort()) {
  const file = join(out, name, 'result.json');
  if (!existsSync(file)) continue;
  const r = JSON.parse(readFileSync(file, 'utf8'));
  if (name.startsWith('worlds')) {
    console.log(`${name}: peakMiB ${r.peakMiB.join('/')} sum ${r.peakMiBSum} heapMost ${r.sampledMostMiB.map((m) => m.heapUsed).join('/')} sampled ${r.sampledTogetherMiB} reads ${r.reads} joined ${r.joined} missed ${r.missed} errors ${r.errors} wrong ${r.wrong} cpu ${r.cpuSeconds} ms ${r.ms} load ${r.loadBefore[0]}->${r.loadAfter[0]} late ${r.joinedStats[0]?.late ?? '-'} built ${r.joinedStats[0]?.built ?? '-'}`);
  } else {
    console.log(`${name}: fin ${r.finished}/${r.viewers} reads ${r.reads.least}-${r.reads.most} mean ${r.reads.mean} p95 ${r.reads.p95} over10 ${r.over10} edge/s ${r.edgeReadsPerSecond} originReads ${r.origin.reads} originMB ${(r.origin.bytes / 1e6).toFixed(2)} viewerMB ${(r.viewerBytes / 1e6).toFixed(1)} first p50~mean ${r.firstPictureMs.mean} p95 ${r.firstPictureMs.p95} caught p95 ${r.caughtUpMs.p95} cpu ${r.origin.cpuSeconds} peak ${r.realPeakMiB} wrong ${r.wrong} errors ${r.errors} load ${r.loadBefore[0].toFixed(1)}->${r.loadAfter[0].toFixed(1)}`);
  }
}
