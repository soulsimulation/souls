// #7655: which build the release's browser checks measured. A dry run (mode no-switch) activates nothing, so its probe,
// walks, poster and stall load the build that stays live, not the candidate; a verdict that does not say so reads as
// one about the candidate (0.165's stall fail was read as a 0.166 regression). Each verdict names the served page's
// build (healthz) beside the candidate's.

/** A page build id as healthz names it. */
export const BUILD = /^we-[0-9a-f]{12}$/;

/** The build a check measured, in words: the candidate's own when the served build is it; otherwise the live one and
 *  "not the candidate"; with no candidate (checks only) the live one. An unread build is said to be unread. */
export function measuredWords(served, candidate = null) {
  const m = BUILD.test(served ?? '') ? served : null;
  if (candidate && m === candidate) return `the candidate ${candidate}`;
  if (candidate) return m ? `live ${m}, not the candidate ${candidate}` : `an unread build (the candidate is ${candidate})`;
  return m ? `live ${m}` : 'an unread live build';
}

/** One check's verdict line: its name, ok or FAILED with its exit code, and the build it measured. */
export const verdictLine = (name, exit, served, candidate = null) =>
  `${name}: ${exit ? `FAILED (exit ${exit})` : 'ok'} on ${measuredWords(served, candidate)}`;

/** The public detail of a failure: the build first when it is not the candidate (the detail is cut at 100
 *  characters), then the checks that failed. */
export function failDetail(failed, served, candidate = null) {
  const list = failed.join(' ');
  return candidate && served === candidate ? list : `${measuredWords(served, candidate)}: ${list}`;
}
