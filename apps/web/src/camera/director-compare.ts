// #6513 (the owner's look): the director's settings to compare, by page flag, for the camera reel's side-by-side takes.
// Not for merge: the setting the owner picks goes into the director itself (PR 7774).
//   (none)            today's settings (A)
//   ?director-cmp=B   wides and aerials at most WIDE_CAP of shots; a new event takes the camera after COVER_AFTER s
//   ?director-cmp=C   B, and stay with the Souls: no town view or thing alone while Souls are present, and the draw
//                     leans toward the busiest group (BUSY_LEAN per member past the first)
type Rec = { scale: string | null };
const read = (): 'B' | 'C' | null => {
  try { const v = new URLSearchParams(location.search).get('director-cmp'); return v === 'B' || v === 'C' ? v : null; } catch { return null; }
};
export const COMPARE: 'B' | 'C' | null = typeof location === 'undefined' ? null : read();
export const WIDE_CAP = .35, COVER_AFTER = 3, BUSY_LEAN = .35, WIDE_WINDOW = 30;
/** Whether one more A or W shot would take the share of wides and aerials over WIDE_CAP (of the last WIDE_WINDOW shots
 *  the rundown has scaled). Always false without a comparison flag. */
export function overWide(): boolean {
  if (!COMPARE) return false;
  const list = ((globalThis as unknown as { __soulsRundown?: Rec[] }).__soulsRundown ?? []).filter((r) => r.scale).slice(-WIDE_WINDOW);
  const wide = list.filter((r) => r.scale === 'A' || r.scale === 'W').length;
  return (wide + 1) / (list.length + 1) > WIDE_CAP;
}
export const staysWithSouls = () => COMPARE === 'C';
