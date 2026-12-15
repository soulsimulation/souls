/** #662: the God button's agent state. 'on' (green border) only when the owner's agent is paired and the inbox says it
 * is connected; not paired or away is 'off', and an inbox not known yet (loading, or its fetch failed) is 'unknown', so
 * neither ever looks connected. The words go into the button's accessible name. */
export type GodAgentState = { live: 'on' | 'off' | 'unknown'; words: string };
export function godAgentState(paired: boolean, inbox: { connected: boolean; unknown?: true } | null, inboxError = false, pending = 0, v2: boolean | null = false): GodAgentState {
  // #7517: on a world the new engine runs (`v2`) only the inbox knows whether the agent is paired, so until it has said
  // the button is 'unknown' too, never "agent not connected". #7583: so is a world whose status has not come yet
  // (`v2` null): the page does not know which engine runs it, nor whether the agent is paired.
  const live = (paired || v2 !== false) && !inboxKnows(inbox) ? 'unknown' : !paired ? 'off' : inbox?.connected ? 'on' : 'off';
  const words = live === 'on' ? 'agent connected' : live === 'off' ? 'agent not connected' : inboxError ? 'agent status unavailable' : 'agent status loading';
  return { live, words: pending ? `${words}, ${pending} pairing request${pending === 1 ? '' : 's'}` : words };
}
/** Whether the owner's agent is paired: the old engine's status counts its agents; on a world the new engine runs only
 *  the creator's mailbox knows, and says so while the agent is connected (#5006 rows 2 and 5). */
export const agentPaired = (agents: number | undefined, inbox: { v2?: true; connected: boolean } | null): boolean =>
  (agents ?? 0) > 0 || (!!inbox?.v2 && inbox.connected);

/** #7517: whether the owner's inbox has said if the agent is connected: not before its first answer, nor while a world
 *  the new engine runs has not had the gateway's word on the agent yet (`unknown`). */
export const inboxKnows = (inbox: { unknown?: true } | null): boolean => !!inbox && !inbox.unknown;
/** What God Mode shows in place of the command box (null: the agent is paired and connected, so the box itself). With
 *  `grant` (a world the new engine runs) or a paired agent, it is 'checking' until the inbox has said (#7517: after a
 *  reload it said "Not connected" and gave the line again while the agent was connected). */
export type GatewayState = 'checking' | 'no-answer' | 'not-paired' | 'connecting' | 'not-connected';
/** #8060: the longest the panel says only that it is checking. After it the state is 'no-answer': it says the world has
 *  not said, and gives the line, so nobody waits without end. The world's word, when it comes, still decides. */
export const CHECKING_MOST_MS = 5000;
export function gatewayState(paired: boolean, inbox: { connected: boolean; unknown?: true } | null, grant: string | null, waited = false): GatewayState | null {
  if (paired && inbox?.connected && !inbox.unknown) return null;
  if ((paired || grant) && !inboxKnows(inbox)) return waited ? 'no-answer' : 'checking';
  return grant ? 'not-connected' : !paired ? 'not-paired' : 'connecting';
}
