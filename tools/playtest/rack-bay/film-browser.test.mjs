import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

for (const name of ['follow-runtime.mjs','build-runtime.mjs']) {
  test(`${name} uses the explicit local bundled-browser admission`, () => {
    const source=readFileSync(new URL(name,import.meta.url),'utf8');
    assert.ok(/launchFilmBrowser\(REPO_ROOT, opt\('browser-cache'\)\)/.test(source), 'explicit bundled-browser admission missing');
    assert.doesNotMatch(source,/chromium\.launch\(\{headless: true\}\)/);
    assert.match(source,/browser-backend\.json/);
  });
}
