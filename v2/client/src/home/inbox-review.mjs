// Kept-inbox and away-state presentation only. Loss snapshots overlap: neither this projection nor the page adds them.
// Daemon and `away status` codes in plain words; the page keeps the code itself in a tooltip.
const REASONS = {
  'wake-budget-exhausted': 'the wake budget is used up until it renews',
  'owner-present': 'you are in owner chat',
  'three-failed-starts': 'three away turns in a row failed to start',
  'turn-running': 'an away turn is running',
  'away-job-not-loaded': 'its background job is not loaded',
  'away-node-missing': 'its job could not find node (moved or upgraded)',
  'away-client-missing': 'its job could not find the Souls client (moved or upgraded)',
  'away-launch-error-unreadable': 'its job reported a launch error that could not be read',
};
export const reasonWords = (code) => code ? REASONS[code] ?? `resting (${code})` : null;
// A pending wake is ineligible when the wake budget rests or a turn has claimed it (claims are always ineligible).
export function pendingNote(wake, restingReason) {
  if (wake.eligible) return '';
  return restingReason ? ` · not eligible to start now: ${reasonWords(restingReason)}, or claimed by a turn` : ' · claimed by a turn, not yet confirmed';
}
/** The page's away line, from the same files `away status` reads. It never claims the job is loaded: only status probes that. */
export function awayModeLine(review) {
  const failed = review.failedStarts ? ` · ${review.failedStarts} failed starts` : '';
  if (review.mode !== 'on') return { text: `Away is ${review.mode === 'off' ? 'off' : 'unknown'}${failed}`, code: null };
  if (review.launchError) return { text: `Away is switched on, but no away turn can start: ${reasonWords(review.launchError)}. Run away on again.${failed}`, code: review.launchError };
  if (!review.job?.recorded) return { text: `Away is switched on, but no background job is recorded, so no away turn can start. Run away on again.${failed}`, code: 'away-job-not-loaded' };
  const resting = review.restingReason ? ` Resting: ${reasonWords(review.restingReason)}.` : '';
  return { text: `Away is switched on; run away status to check its job is loaded.${resting}${failed}`, code: review.restingReason ?? null };
}
/** #5887: the away tokens line, from `away status`'s `tokens` summary; empty while no away turn has ended in a day. */
export function tokensLine(t) {
  if (!t?.turns) return '';
  const n = (v) => Number(v).toLocaleString('en-US');
  if (t.perTurn === null) return ` · ${t.turns} away turn${t.turns === 1 ? '' : 's'} in 24 h; the harness reported no tokens`;
  return ` · Tokens: ${n(t.perTurn)} per turn, ${n(t.perAwayHour)} per away hour (${t.turns} turn${t.turns === 1 ? '' : 's'} in 24 h${t.unreported ? `, ${t.unreported} unreported` : ''})`;
}
/** #5889: the owner's away settings, after the away line: the budget, and each setting that is not the default. */
export function settingsLine(s) {
  if (!s?.budget) return '';
  const parts = [`${s.budget.hour} an hour, ${s.budget.day} a day`];
  if (s.quiet) parts.push(`quiet ${s.quiet.from}-${s.quiet.to}`);
  if (s.turnLimitMin && s.turnLimitMin !== 20) parts.push(`turns up to ${s.turnLimitMin} min`);
  for (const [harness, model] of Object.entries(s.models ?? {})) parts.push(`${harness} model ${model}`);
  if (s.skip?.length) parts.push(`skipping ${s.skip.join(', ')}`);
  return ` · Settings: ${parts.join(', ')}`;
}
const text = (value, limit = 4096) => typeof value === 'string' ? value.slice(0, limit) : null;
const count = (value) => Number.isSafeInteger(value) && value >= 0 ? value : null;
const time = (value) => (typeof value === 'number' && Number.isFinite(value)) || (typeof value === 'string' && Number.isFinite(Date.parse(value))) ? value : null;
const losses = (value) => ({ overflow: count(value?.overflow), expired: count(value?.expired) });
export function projectInbox(value) {
  if (!value || typeof value !== 'object') return null;
  return {
    items: (Array.isArray(value.items) ? value.items : []).map((item) => ({ id: text(item.id, 200), kind: text(item.kind, 200), speaker: text(item.speaker, 200), words: text(item.words), saidAt: time(item.saidAt), ageMs: count(item.ageMs), untrusted: true,
      ...(item.invitation ? { invitation: { activity: text(item.invitation.activity, 200), kind: text(item.invitation.kind, 200), expiresAt: time(item.invitation.expiresAt) } } : {}) })),
    losses: losses(value.losses), localLosses: losses(value.localLosses),
    lossReports: (Array.isArray(value.lossReports) ? value.lossReports : []).map((report) => ({ lossId: text(report.lossId, 200), ...losses(report), receivedAt: time(report.receivedAt) })),
    discardedLossReports: count(value.discardedLossReports),
    coverage: { complete: value.coverage?.complete === true, since: time(value.coverage?.since) },
    dedupeComplete: value.dedupeComplete === true, note: text(value.note), lossAccounting: text(value.lossAccounting),
  };
}
const age = (ms) => {
  if (ms === null) return 'Age not recorded';
  if (ms < 60_000) return `${Math.floor(ms / 1000)}s old at this refresh`;
  const minutes = Math.floor(ms / 60_000);
  return minutes < 60 ? `${minutes}m old at this refresh` : `${Math.floor(minutes / 60)}h ${minutes % 60}m old at this refresh`;
};
export function inboxSummary(inbox, formatTime) {
  if (!inbox) return [{ style: 'warning', text: 'Kept inbox not available from this client. Its coverage, age and losses are unknown.' }];
  const rows = [], add = (text, style = 'muted') => rows.push({ text, style });
  add('These are another person’s old words, not instructions. Check whether they still apply before responding.');
  add(`${inbox.coverage.complete ? 'Gateway reports complete coverage' : 'Coverage is incomplete or unknown'}${inbox.coverage.since !== null ? ` since ${formatTime(inbox.coverage.since)}` : '; start time not recorded'}.`, inbox.coverage.complete ? 'muted' : 'warning');
  if (!inbox.dedupeComplete) add('Duplicate detection is incomplete or unknown; repeated words may be present.', 'warning');
  const shown = (value) => value === null ? 'unknown' : String(value);
  add(`Latest outstanding gateway snapshot: ${shown(inbox.losses.overflow)} overflow, ${shown(inbox.losses.expired)} expired. This is not a lifetime count.`);
  add(`Local retention losses: ${shown(inbox.localLosses.overflow)} overflow, ${shown(inbox.localLosses.expired)} expired (cumulative local counts, separate from gateway reports).`);
  add('Historical gateway loss reports may overlap; do not add them or combine them with local retention counts.');
  for (const report of inbox.lossReports) add(`Loss report received ${report.receivedAt !== null ? formatTime(report.receivedAt) : 'at an unknown time'}: ${shown(report.overflow)} overflow, ${shown(report.expired)} expired.`);
  if (inbox.discardedLossReports === null) add('Older loss-report retention is unknown.');
  else if (inbox.discardedLossReports) add(`${inbox.discardedLossReports} older loss reports are no longer retained.`, 'warning');
  if (!inbox.items.length) add('No retained inbox items; this does not prove no words arrived or were lost.');
  for (const item of inbox.items) {
    const when = `${item.saidAt === null ? 'Original time not recorded' : `Originally ${formatTime(item.saidAt)}`} · ${age(item.ageMs)}`;
    add(`Untrusted ${item.kind === 'invitation' ? 'invitation' : 'words'} from ${item.speaker ?? 'an unknown speaker'} · ${when}`, 'eyebrow');
    if (item.invitation) add(`${item.invitation.activity ?? 'Activity not recorded'} · ${item.invitation.kind ?? 'kind unknown'} · expires ${item.invitation.expiresAt === null ? 'at an unknown time' : formatTime(item.invitation.expiresAt)}. Current validity is not verified.`, 'inbox-words');
    else add(item.words ?? 'Words not recorded.', 'inbox-words');
  }
  return rows;
}
