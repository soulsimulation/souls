// #1938: the released 2.32.0 client, committed gzipped, is the bytes that release recorded. #6563: its upgrade and its
// refusals against the old world's own manifest and routes went with the old engine.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';

const SOUL = fileURLToPath(new URL('./soul/', import.meta.url)), RELEASED = join(SOUL, 'released/2.32.0');
// The hashes SOURCES.json recorded when 2.32.0 was released (#1875, commit 4914e6788).
const RECORDED = { 'eden.mjs': 'b714263638d766d6a272f4f2f625ec79ec7b803964fa1b270f85215eb0360c52', 'skill.md': '9e0f4b792648af9a1d2f1da1558354a409d0eac3998b50ed5f8c26cb8169d945' };
const released = (file) => gunzipSync(readFileSync(join(RELEASED, `${file}.gz`)));
const sha = (b) => createHash('sha256').update(b).digest('hex');

test('A1: the committed 2.32.0 client and skill are the bytes that release recorded', () => {
  for (const [file, hash] of Object.entries(RECORDED)) assert.equal(sha(released(file)), hash, file);
});
