// A live test seat starts as a newcomer's default (#8238, from #8239): its own fresh HOME with an empty `~/.claude`, and
// nothing of the tester's Claude Code: no settings, no sandbox, no auto-mode rules, no deny list. #8124's refusals came
// from seats that ran on the tester's own configuration (`CLAUDE_CONFIG_DIR` pointed at it); fresh seats passed pairing
// 15 of 15 with no allow rule. The seat signs in as first-day's `walkHome` makes it: on macOS its home links the tester's
// login keychain (where the app keeps its login), elsewhere the tester's long-lived token (`CLAUDE_CODE_OAUTH_TOKEN`).
//
// Every runner that starts the real app for a seat checks its environment here first and refuses one that would bring the
// tester's configuration.
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

const within = (d, top) => d === top || d.startsWith(top === '/' ? '/' : `${top}/`);

/** Why a seat's environment would bring the tester's Claude Code settings (empty when it starts as a newcomer):
 *  its HOME is the tester's (or holds it), or `CLAUDE_CONFIG_DIR` names any folder but the seat's own `~/.claude`. */
export function testerSettingsIn(env, { tester = homedir(), testerConfig = process.env.CLAUDE_CONFIG_DIR ?? null } = {}) {
  const why = [];
  const home = env?.HOME ? resolve(env.HOME) : null;
  const theirs = [tester, testerConfig].filter(Boolean).map((d) => resolve(d));
  if (!home) why.push('the seat has no HOME of its own');
  else if (theirs.some((d) => within(d, home) || within(home, d))) why.push(`the seat's HOME is the tester's (${home})`);
  const cfg = env?.CLAUDE_CONFIG_DIR ? resolve(env.CLAUDE_CONFIG_DIR) : null;
  if (cfg && (!home || cfg !== join(home, '.claude'))) why.push(`the seat's CLAUDE_CONFIG_DIR is not its own ~/.claude (${cfg})`);
  return why;
}

/** Throws when a seat's environment would bring the tester's settings; → env */
export function assertNewcomer(env, opts) {
  const why = testerSettingsIn(env, opts);
  if (why.length) throw new Error(`a live seat starts as a newcomer's default, with nothing of the tester's: ${why.join('; ')}`);
  return env;
}
