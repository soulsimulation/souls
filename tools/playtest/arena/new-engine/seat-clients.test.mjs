// Which process each seat's client is (#5442), with made-up pgrep and ps answers. Nothing is started or signalled.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { clientsNow, literal } from './seat-clients.mjs';

const SEATS = [{ label: 'ada', home: '/d/S.1/seats/ada/.souls' }];
const asking = (found, started, calls = []) => async (file, args) => { calls.push([file, ...args]); return file === 'pgrep' ? found : { code: 0, out: started }; };

test('only that seat\'s own client is asked for, by its whole home folder, and only its id and start time are kept', async () => {
  const calls = [], got = await clientsNow(SEATS, asking({ code: 0, out: '4321\n' }, 'Mon Nov 30 19:08:37 2026\n', calls));
  assert.deepEqual(got, { ada: { pid: 4321, started: 'Mon Nov 30 19:08:37 2026' } });
  assert.deepEqual(calls, [['pgrep', '-f', '--', 'daemon[.]mjs --home /d/S\\.1/seats/ada/\\.souls '], ['ps', '-o', 'lstart=', '-p', '4321']]);
  // the pattern matches that client's own command line and no other seat's, home's or program's
  const re = new RegExp(calls[0][3]);
  assert.ok(re.test('node /r/v2/client/src/daemon/daemon.mjs --home /d/S.1/seats/ada/.souls --soul s_1 --pkg /p'));
  for (const other of ['node daemon.mjs --home /d/S.1/seats/adam/.souls --soul x', 'node daemon.mjs --home /d/S.1/seats/ada/.souls2 --soul x', 'node daemon.mjs --home /d/Sx1/seats/ada/.souls --soul x', calls[0].join(' ')]) assert.ok(!re.test(other), other);
  assert.ok(new RegExp(`^${literal('/a.b+c(d)[e]^f$')}$`).test('/a.b+c(d)[e]^f$'));
});

test('none, several, a failure or an odd answer is "not read", never another process', async () => {
  for (const [found, started, why] of [[{ code: 1, out: '' }, '', /0 clients/], [{ code: 0, out: '1\n2\n' }, '', /2 clients/], [{ code: 2, out: '' }, '', /pgrep failed/], [{ code: 'ENOENT', out: '' }, '', /not read/],
    [{ code: 0, out: 'token_f0\n' }, '', /0 clients/], [{ code: 0, out: '7\n' }, 'token_f0f0', /start time/], [{ code: 0, out: '7\n' }, '', /start time/]]) {
    const got = await clientsNow(SEATS, asking(found, started));
    assert.match(got.ada.why, why);
    assert.ok(!JSON.stringify(got).includes('token') && got.ada.pid === undefined);
  }
});

test('the client\'s daemon does name its home that way on its command line', () => {
  assert.ok(readFileSync(join(REPO_ROOT, 'v2/client/src/daemon/client.mjs'), 'utf8').includes("join(here, 'daemon.mjs'), '--home', home, '--soul', soul"));
});
