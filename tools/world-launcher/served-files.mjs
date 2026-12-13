// The world addresses a public page may link, `/w/<slug>/<file>` (tools/docs/lint.mjs). What a world actually serves
// is its release's own list, the served set's soul-client.json (cutover.mjs and v2/client/served/serve.mjs read it,
// #6341), beside /v1/config, and /llms.txt, the launcher's page about the world (#8156); this list names the files every release carries.
export const SERVED_WORLD_FILES = new Set(['/v1/config', '/soul.mjs', '/soul.mjs.sha256', '/eden.mjs', '/eden.mjs.sha256', '/skill.md', '/creator.md', '/instructions.md', '/safety.md', '/llms.txt', '/replica.js', '/replica_bg.wasm']);
