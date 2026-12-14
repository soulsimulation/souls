// From the paste to the click on Approve (#6411), on either flow, with the same code:
// - today's page: the agent runs `pair`, shows a link and a code, and ends its turn waiting for the person. The card
//   may come (and be approved) while the turn still runs; once the turn has ended waiting for the person, the person
//   types "I approved it." (a typed reply, counted);
// - `pair --wait` (#6416): the agent's command waits for the click and the card comes while it still runs. The person
//   approves it and types nothing; the code reaches the agent when the command ends.
// From the paste on the person watches the page for an approval card and clicks Approve once it shows the Soul's name
// (any name: the agent may have chosen it), or after `unnamedSec` with none (the card may never show one). Between turns the person answers only the agent's
// own questions (`personReply`). A turn refused by the agent's safety check or permissions (`turn.refused`) ends the
// pairing at once with nothing typed back (#8238): `refused` names it. Nothing here knows a browser: `cardOnPage` and
// `approve` are the page's.
import { pairingIn, personReply, waitsForPerson } from './agent.mjs';

const pause = (ms) => new Promise((r) => setTimeout(r, ms));

/**
 * @param o.prompt      the line pasted into the agent
 * @param o.turn        (text) → Promise of a turn ({events, final}); the turn runs while the page is watched
 * @param o.cardOnPage  () → Promise of the pending card on the page ({code, name}) or null
 * @param o.approve     (card) → Promise of who approved ("the card on the page") or null
 * @param o.name        the Soul's name the person gives (null on the World path)
 * @param o.onReply     (reply) a typed reply, before it is sent
 * @param o.told        (text) → Promise of a turn: the person's "I approved it." (default `turn`)
 * → {pairing, approvedBy, card, cardAt, approvedAt, duringTurn, typed: [{text, why}], running, turns, refused}
 *   `running` is the turn still going at the click (pair --wait), or the person's "I approved it." (today's page).
 */
export async function pairToApproval({ prompt, turn, cardOnPage, approve, told = turn, name = null, onReply = () => {}, maxTurns = 6, cardWaitSec = 10, unnamedSec = 10, pollMs = 500, sleep = pause, now = Date.now }) {
  const out = { pairing: null, approvedBy: null, card: null, cardAt: null, approvedAt: null, duringTurn: false, typed: [], running: null, turns: 0, refused: null };
  let said = prompt, unnamedSince = null;
  // one look at the page: a card that names the Soul is approved at once; one that names none, after `unnamedSec`
  const look = async () => {
    const c = await cardOnPage();
    if (!c) return false;
    out.cardAt ??= now(); out.card = c;
    const named = !name || !/^(…|\.\.\.|unnamed|your soul|your agent is asking)?$/i.test((c.name ?? '').trim());
    unnamedSince ??= now();
    if (!named && now() - unnamedSince < unnamedSec * 1000) return false;
    out.approvedBy = await approve(c);
    if (out.approvedBy) { out.approvedAt = now(); if (!named) out.unnamed = c.name ?? null; }
    return !!out.approvedBy;
  };
  for (let i = 0; i < maxTurns && !out.approvedBy; i++) {
    let done = false, result = null;
    const running = turn(said).then((r) => { done = true; result = r; return r; });
    out.turns++;
    while (!done) {
      if (await look()) break;
      if (!done) await sleep(pollMs);
    }
    if (out.approvedBy && !done) {
      // approved while the turn runs: the turn's end says whether the agent now waits for the person
      out.duringTurn = true;
      out.running = running.then((r) => {
        out.pairing ??= pairingIn(r.events);
        if (r.refused) { out.refused = r.refused; return r; }
        if (!waitsForPerson(r.final)) return r;
        out.typed.push({ text: 'I approved it.', why: 'approved' });
        return told('I approved it.');
      });
      break;
    }
    const r = result ?? await running;
    out.pairing ??= pairingIn(r.events);
    // refused: the seat has ended; nothing is typed back, not even "I approved it."
    if (r.refused) { out.refused = r.refused; return out; }
    if (out.approvedBy) break;
    if (out.pairing) {
      // the agent ended its turn on the code: the person looks at the open page for the card
      for (const t0 = now(); now() - t0 < (cardWaitSec + unnamedSec) * 1000; await sleep(pollMs)) if (await look()) break;
      break;
    }
    const reply = personReply(r.final, { name, refused: r.refused });
    if (!reply) break;
    onReply(reply);
    out.typed.push({ text: reply.text, why: reply.why });
    said = reply.text;
  }
  // approved after the agent ended its turn: it waits for the person, who says so, a typed reply
  if (out.approvedBy && !out.duringTurn) { out.typed.push({ text: 'I approved it.', why: 'approved' }); out.running = told('I approved it.'); }
  return out;
}
