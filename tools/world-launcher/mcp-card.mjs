// The site's docs index. (Its retired MCP card's 410 went with #6198: the chat-app connector, v2/client/src/mcp, answers
// /.well-known/mcp/server.json and /w/<slug>/mcp behind the front door.)

/** The root llms.txt (the build's docs index) with a Worlds section: each listed world's reader. */
export function siteLlmsTxt(docsIndex, { origin, base = '', worlds = [] }) {
  if (!worlds.length) return docsIndex;
  const lines = worlds.map((w) => `- [${String(w.name).replace(/[[\]\n]/g, ' ').trim() || w.slug}](${origin}${base}/w/${w.slug}/llms.txt): a world in Souls, live at ${origin}${base}/w/${w.slug}/`);
  return `${docsIndex.trimEnd()}\n\n## Worlds\n\n${lines.join('\n')}\n`;
}
