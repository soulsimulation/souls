// Full bundled Chromium, with explicit ignored-local assets and an isolated temporary profile.
import {statSync} from 'node:fs';
import {relative, isAbsolute} from 'node:path';
import {localOutputPath} from './input-path.mjs';

export async function launchFilmBrowser(root, cache, {env = process.env, load = () => import('playwright')} = {}) {
  const browserCache = localOutputPath(root, cache);
  if (!statSync(browserCache).isDirectory()) throw Error('film browser cache is not a directory');
  const temporary = localOutputPath(root, env.TMPDIR);
  if (!statSync(temporary).isDirectory()) throw Error('film browser temporary directory missing');
  env.PLAYWRIGHT_BROWSERS_PATH = browserCache;
  // Set the cache before importing Playwright. A previously cached default registry is refused below.
  const {chromium} = await load();
  const executable = localOutputPath(root, chromium.executablePath());
  const path = relative(browserCache, executable);
  if (isAbsolute(path) || path === '..' || path.startsWith('../') || !statSync(executable).isFile())
    throw Error('film browser executable is outside its explicit cache');
  return chromium.launch({channel: 'chromium', headless: true, env: {...env}});
}

/** Only a backend category leaves the page; never expose device/vendor identity. */
export async function filmBrowserBackend(page) {
  return page.evaluate(() => {
    const canvas = document.createElement('canvas');
    const gl = canvas.getContext('webgl2') ?? canvas.getContext('webgl');
    if (!gl) return {webgl: false, backend: 'unknown'};
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    const renderer = info ? String(gl.getParameter(info.UNMASKED_RENDERER_WEBGL)) : '';
    const backend = /swiftshader|llvmpipe|software/i.test(renderer) ? 'software'
      : /metal/i.test(renderer) ? 'metal' : 'unknown';
    gl.getExtension('WEBGL_lose_context')?.loseContext();
    return {webgl: true, backend};
  });
}
