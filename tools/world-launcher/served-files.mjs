// The files a world moved to the new engine serves under its route, `/w/<slug>/<file>` (answered by cutover.mjs).
// The one list: the docs link check (tools/docs/lint.mjs) builds the world files a page may link from it.
export const SERVED_WORLD_FILES = new Set(['/v1/config', '/eden.mjs', '/eden.mjs.sha256', '/skill.md', '/creator.md', '/instructions.md', '/llms.txt', '/replica.js', '/replica_bg.wasm']);
