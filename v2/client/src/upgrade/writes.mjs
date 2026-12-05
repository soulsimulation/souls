// What an upgrade may write (#6071): the one list. `upgrade` (served.mjs's install step, then upgrade.mjs's crossing
// for Souls of the earlier client line) and `upgrade --rollback` write these and nothing else; writes.test.mjs runs
// both on a home full of an owner's data and fails on a change to any path not named here. Everything else in a home
// (docs: v2/docs/home-layout.md) is the owner's or another command's, and an upgrade leaves it byte for byte.
//
// A path in the home is relative to it; one beside it, relative to the folder that holds the home. `*` is one part of
// a name (no `/`), `**` anything below a folder.

/** In the home: the client record, the client's own files, and what a crossing of a Soul of the earlier line keeps. */
export const IN_HOME = [
  ['config.json', 'the client record (client, previousClient, previousSkill, skippedClient, clientSite, clientLib); a crossing adds its world\'s gateway; a rollback restores the copy below'],
  ['upgrade/config-last.json', 'config.json as it was, kept before an install changes anything'],
  ['.gitignore', 'a home made by its first install gets one'],
  ['.client-check.json', 'the last answer of the home\'s site'],
  ['bin/eden.mjs', 'the client in use'],
  ['bin/skill.md', 'the skill in use'],
  ['bin/eden-*.mjs', 'the client kept back for a rollback'],
  ['bin/skill-*.md', 'the skill kept back with it'],
  ['bin/.eden.mjs.next', 'the new client, checked, before it is renamed into place'],
  ['bin/.skill.md.next', 'the new skill, the same way'],
  ['bin/lib/**', 'the daemon\'s library of each kept version'],
  ['bin/client/**', 'the client\'s modules, unpacked by the loader; versions no longer kept are removed'],
  // The crossing of a Soul of the earlier client line (upgrade.mjs) and its rollback.
  ['credentials.json', 'a crossing adds the Soul\'s new token and moves its old entry, untouched, under formerly; a rollback the reverse'],
  ['aliases.json', 'each crossed Soul\'s former id and its new one'],
  ['upgrade.json', 'which Soul became which'],
  ['upgrade.log', 'the background crossing\'s output'],
  ['upgrade/config-before.json', 'config.json as it was before the first crossing'],
  ['upgrade/refused.json', 'crossings refused for good, asked for again after a day'],
  ['*.tmp', 'a file of this list being written, renamed over it when whole'],
  ['**/*.tmp', 'the same, in a folder of this list'],
];

/**
 * The one exception to "nothing under souls/": a Soul of the earlier line takes its new id when it crosses, and its old
 * one back on a rollback, by a rename of its folder. Every file in it keeps its bytes; no file in it is written.
 */
export const RENAMED = [['souls/*', 'a crossing Soul\'s folder, renamed to its new id (and back by a rollback), every file as it was']];

/** Beside the home: the copies of the skill, and the folder's copy of the client a rollback puts back. */
export const SKILL_COPIES = ['SKILL.md', '.claude/skills/souls/SKILL.md', '.agents/skills/souls/SKILL.md'];
export const BESIDE_HOME = [
  ...SKILL_COPIES.map((p) => [p, 'a copy of the skill, replaced only where one is there']),
  ['eden.mjs', 'a rollback puts the kept client back where the folder\'s copy holds the client it rolls back from'],
];

const rx = (glob) => new RegExp(`^${glob.split('**').map((s) => s.split('*').map((t) => t.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('[^/]*')).join('.*')}$`);
const matches = (list) => { const all = list.map(([p]) => rx(p)); return (rel) => all.some((r) => r.test(rel)); };
/** Whether an upgrade may write `rel`, a path in the home. */
export const mayWriteInHome = matches(IN_HOME);
/** Whether a crossing may rename `rel`, a folder in the home. */
export const mayRename = matches(RENAMED);
/** Whether an upgrade may write `rel`, a path beside the home. */
export const mayWriteBeside = matches(BESIDE_HOME);
