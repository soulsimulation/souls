// The outside check's worker (#8112): check.mjs, run by the CDN provider's schedule (wrangler.toml, every five
// minutes), its state in the KV namespace bound as STATE. It serves no page: any request is answered 404.
import { run } from './check.mjs';

export default {
  async scheduled(_controller, env, ctx) {
    ctx.waitUntil(run(env, env.STATE));
  },
  async fetch() {
    return new Response('not found', { status: 404 });
  },
};
