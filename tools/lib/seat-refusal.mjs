// A test seat's refusals (#8238). A seat is a Claude Code session a runner drives as a person's own agent. When the
// session's own safety check (auto mode's) or its permissions refuse an action, the seat ends at once and nothing is
// typed back to it: no "go ahead", no rule added, no next line. A script never answers a safety refusal.
//
// Every runner's way of starting a turn (first-day's `say` and `liveSession`, the arena's `claude-headless` turn) asks
// `seatEnded` first and sends nothing to a session that was refused; each watches its events with `refusalOf` and stops
// the process at the first one. The runner then reports the seat as refused, with the refusal's text, and leaves it out
// of its results. A world's refusal (`"ok":false` from the client) is no refusal of the seat's: the seat goes on.

/** The app's words when its permissions or its safety check refuse a tool call (a tool result marked as an error). Not a
 *  bare "permission denied", which a shell prints for a file. */
export const REFUSAL_RE = new RegExp([
  "haven't granted it yet",
  'Permission to use \\S+[^\\n]{0,200}has been denied',
  'Permission for this action has been denied',
  'has been denied by (?:the )?(?:auto mode|classifier|user|permission)',
  'blocked by (?:the )?(?:auto mode|(?:fast )?classifier)',
  "auto mode(?:'s)? (?:safety )?(?:check|classifier)",
  'Blocked by (?:fast )?classifier',
  "The user doesn't want to proceed with this tool use",
  '\\[(?:Undermining Oversight|Unauthorized Access)\\]',
].join('|'), 'i');

const textOf = (c) => (typeof c?.content === 'string' ? c.content : Array.isArray(c?.content) ? c.content.map((x) => (typeof x === 'string' ? x : x?.text ?? '')).join('\n') : '');
const inputOf = (input) => (input == null ? null : String(input.command ?? input.url ?? input.file_path ?? JSON.stringify(input)).slice(0, 400));

/** One event of a seat's stream (`claude -p --output-format stream-json`) → the refusal it shows, or null:
 *  {by: 'permissions' | 'safety', tool, input, text}. A tool call whose result is the app's refusal, a turn's result
 *  that lists denied calls (`permission_denials`), or a model reply that stopped on a refusal. `calls` maps a tool
 *  call's id to its {name, input}, filled as the stream is read. */
export function refusalOf(e, calls = new Map()) {
  if (!e || typeof e !== 'object') return null;
  if (e.type === 'assistant') {
    for (const c of e.message?.content ?? []) if (c?.type === 'tool_use') calls.set(c.id, { name: c.name, input: c.input });
    if (e.message?.stop_reason === 'refusal') return { by: 'safety', tool: null, input: null, text: 'the model stopped on a refusal' };
    return null;
  }
  if (e.type === 'user') {
    for (const c of e.message?.content ?? []) {
      if (c?.type !== 'tool_result' || !c.is_error) continue;
      const text = textOf(c);
      if (!REFUSAL_RE.test(text)) continue;
      const call = calls.get(c.tool_use_id) ?? {};
      return { by: /auto mode|classifier|\[[A-Z]/i.test(text) ? 'safety' : 'permissions', tool: call.name ?? null, input: inputOf(call.input), text: text.slice(0, 600) };
    }
    return null;
  }
  if (e.type === 'result') {
    const d = (e.permission_denials ?? [])[0];
    if (d) return { by: 'permissions', tool: d.tool_name ?? null, input: inputOf(d.tool_input), text: `the app refused ${d.tool_name ?? 'a tool call'}${d.tool_input ? `: ${inputOf(d.tool_input)}` : ''}` };
    if (e.stop_reason === 'refusal') return { by: 'safety', tool: null, input: null, text: 'the model stopped on a refusal' };
  }
  return null;
}

/** The first refusal in a stream, or null. */
export function refusalIn(events) {
  const calls = new Map();
  for (const e of events ?? []) { const r = refusalOf(e, calls); if (r) return r; }
  return null;
}

/** Sessions that were refused, in this process: nothing is ever sent to one again. */
const ended = new Map();
/** Marks a session refused (its id from the stream; a seat whose first turn was refused may have none yet). */
export function endSeat(sessionId, refusal) { if (sessionId) ended.set(sessionId, refusal); return refusal; }
/** The refusal that ended this session, or null: a runner sends it nothing. */
export const seatEnded = (sessionId) => (sessionId ? ended.get(sessionId) ?? null : null);

/** A runner's stop for a refused seat, thrown where a script would otherwise go on typing. */
export class SeatRefused extends Error {
  constructor(refusal) { super(`the seat was refused by its app's ${refusal?.by === 'safety' ? 'safety check' : 'permissions'}: ${refusal?.text ?? 'no text'}`); this.name = 'SeatRefused'; this.refusal = refusal; }
}

/** How a report names a refused seat. */
export const refusedLine = (r) => `refused by the seat's ${r?.by === 'safety' ? 'safety check' : 'permissions'}${r?.input ? ` at \`${r.input}\`` : ''}: ${r?.text ?? ''}`;
