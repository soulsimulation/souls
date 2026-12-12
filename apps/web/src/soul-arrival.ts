// #7892: the owner is shown which Soul on the page is theirs. On 12 Dec an owner paired a Soul from a chat app with the
// world page open and nothing on the page said which body was his: the approval card that follows a new Soul
// (V2PairDialog.tsx) is only on a page that saw the request, and a chat app asks from its own server. So the page also
// watches the signed-in person's own list of Souls (the directory's, as the navbar shows it): a Soul that joins the list
// while the page is open is newly approved, and once its body is in this page's picture it gets the same arrival as an
// approval on the card (requestFollowSoul with `approved`): the camera follows it, it is selected (its name label stays
// shown and its card opens), and the card says one line, `arrivalNote`. Display only: the directory's list says whose
// it is; the camera observes the world.

/** The line the page says over a newly approved Soul's card. */
export function arrivalNote(name: string | null | undefined): string {
  const n = typeof name === 'string' ? name.trim() : '';
  return n ? `This is ${n}, your Soul.` : 'This is your Soul.';
}

/** How long a Soul newly on the owner's list is waited for to reach this page's picture: a chat app's Soul joins at
 *  the chat's first call after its sign-in, which can be minutes later. */
export const ARRIVAL_WAIT_MS = 10 * 60_000;

/**
 * Which of the owner's Souls are newly approved while this page is open. `listed(ids)` takes each list the directory
 * answered (never one still loading): the first is what the person already had; an id in a later one that no earlier
 * one held is waiting to arrive. `due(present, now)` gives the waiting Souls whose bodies are now in the picture, each
 * once, and forgets those that waited past ARRIVAL_WAIT_MS. `announced(id)` is an arrival the card made itself.
 */
export class ArrivalWatch {
  private known: Set<string> | null = null;
  private readonly waiting = new Map<string, number>();
  private readonly done = new Set<string>();
  listed(ids: readonly string[], now: number): void {
    if (!this.known) { this.known = new Set(ids); return; }
    for (const id of ids) if (!this.known.has(id)) { this.known.add(id); if (!this.done.has(id)) this.waiting.set(id, now); }
  }
  announced(id: string): void { this.done.add(id); this.waiting.delete(id); }
  due(present: (id: string) => boolean, now: number): string[] {
    const out: string[] = [];
    for (const [id, since] of this.waiting) {
      if (now - since > ARRIVAL_WAIT_MS) this.waiting.delete(id);
      else if (present(id)) { this.waiting.delete(id); this.done.add(id); out.push(id); }
    }
    return out;
  }
  get pending(): number { return this.waiting.size; }
}

/**
 * The Souls in this page's picture, as they join: `seen(ids)` is true when one is there that was not before (never for
 * the first picture). The page then asks the directory for the person's list again, so a Soul approved elsewhere (a chat
 * app's sign-in, another device) is known when its body arrives, with no polling.
 */
export class JoinWatch {
  private known: Set<string> | null = null;
  seen(ids: Iterable<string>): boolean {
    if (!this.known) { this.known = new Set(ids); return false; }
    let joined = false;
    for (const id of ids) if (!this.known.has(id)) { this.known.add(id); joined = true; }
    return joined;
  }
}
