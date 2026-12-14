// The public changelog page (<base>/changelog, issue #388): CHANGELOG.md rendered to static HTML when the web app is
// built (vite.config.ts `changelogPage`, into changelog.html), so the page ships with its release and loads no script.
// No runtime API/GitHub record collection; reviewed journal posters/clips may load from GitHub release assets.
// CHANGELOG.md is what tools/changelog/compile.mjs writes:
//   ## <version> (<YYYY-MM-DD>)    a release; any other `## ` heading (## Earlier) is a closing note
//   ### Features | Fixes | …        a group inside a release
//   - one line                       an entry (indented lines continue it); other lines are paragraphs
// Plain text only: entry text is escaped, and only `code` spans become markup.

export type ChangelogBlock = { kind: 'group'; title: string; items: string[] } | { kind: 'text'; text: string };
export type ChangelogRelease = { version: string; date: string; blocks: ChangelogBlock[] };
export type ChangelogNote = { title: string; text: string[] };
export type Changelog = { releases: ChangelogRelease[]; notes: ChangelogNote[] };

const RELEASE = /^## +(\S+) +\((\d{4}-\d{2}-\d{2})\) *$/;

/** Parses CHANGELOG.md; throws when it names no release, so a broken file fails the build instead of an empty page. */
export function parseChangelog(md: string): Changelog {
  const releases: ChangelogRelease[] = [], notes: ChangelogNote[] = [];
  let release: ChangelogRelease | null = null, note: ChangelogNote | null = null, item: { items: string[] } | null = null;
  for (const raw of md.replace(/\r\n?/g, '\n').split('\n')) {
    const line = raw.trimEnd();
    if (line.startsWith('## ')) {
      const m = RELEASE.exec(line);
      item = null;
      if (m) { release = { version: m[1]!, date: m[2]!, blocks: [] }; releases.push(release); note = null; }
      else { note = { title: line.slice(3).trim(), text: [] }; notes.push(note); release = null; }
      continue;
    }
    if (!release && !note) continue;   // the file's own title and intro: the page has its own
    if (note) { if (line.trim()) note.text.push(line.trim()); continue; }
    if (line.startsWith('### ')) { const g = { kind: 'group' as const, title: line.slice(4).trim(), items: [] }; release!.blocks.push(g); item = g; continue; }
    const bullet = /^[-*] +(.*)$/.exec(line);
    if (bullet) {
      if (!item) { const g = { kind: 'group' as const, title: '', items: [] }; release!.blocks.push(g); item = g; }
      item.items.push(bullet[1]!.trim());
      continue;
    }
    if (!line.trim()) continue;
    if (item && /^\s+\S/.test(raw) && item.items.length) { item.items[item.items.length - 1] += ' ' + line.trim(); continue; }
    item = null;
    release!.blocks.push({ kind: 'text', text: line.trim() });
  }
  if (!releases.length) throw Error('CHANGELOG.md: no release headings ("## <version> (<YYYY-MM-DD>)"), so the changelog page would be empty');
  return { releases, notes };
}

const ESC: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
export const escapeHtml = (s: string) => s.replace(/[&<>"']/g, (c) => ESC[c]!);

/** Escaped text with `code` spans as <code>. */
export function inline(text: string): string {
  return text.split(/(`[^`]+`)/).map((part) => (/^`[^`]+`$/.test(part) ? `<code>${escapeHtml(part.slice(1, -1))}</code>` : escapeHtml(part))).join('');
}

/** A release's anchor: `v0.105`, `v0.67` (stable, so a visitor can link one release). */
export const releaseId = (version: string) => 'v' + version.replace(/[^A-Za-z0-9._-]/g, '-');

const LONG_DATE = new Intl.DateTimeFormat('en', { year: 'numeric', month: 'long', day: 'numeric', timeZone: 'UTC' });
const longDate = (iso: string) => { const t = Date.parse(iso + 'T00:00:00Z'); return Number.isNaN(t) ? iso : LONG_DATE.format(t); };

/** Explicit public projection only; never pass a private board snapshot into this renderer. */
export type PublicJournal = {
  id: string; version: string; date: string; title: string; result: string; limitations: string;
  source: { url: string; commit: string; capturedOn: string; environment: 'historical-test' | 'isolated-test' | 'production' };
  media: { kind: 'video' | 'image'; url: string; poster?: string; alt: string; status: 'available' | 'retired' };
};

function publicUrl(value: unknown, media: boolean): string {
  if (typeof value !== 'string') throw Error('Public journal: URL must be text');
  const u = new URL(value);
  if (u.protocol !== 'https:' || u.username || u.password || u.port || u.search || u.hash || u.href !== value)
    throw Error('Public journal: canonical HTTPS URL required');
  // Canonical href equality above also rejects dot-segment/backslash normalization before allowlisting paths.
  const allowed = media
    ? (u.origin === 'https://cdn.soul.game' && /^\/public-journal\/[A-Za-z0-9._/-]+$/.test(u.pathname)) ||
      (u.origin === 'https://github.com' && /^\/(?:soulsimulation|genekogan)\/(?:souls|soulsimulation)\/releases\/download\/proofs(?:-\d+)?\/[A-Za-z0-9._-]+$/.test(u.pathname))
    : u.origin === 'https://github.com' && /^\/(?:soulsimulation|genekogan)\/(?:souls|soulsimulation)\/(?:pull\/\d+|commit\/[a-f0-9]{40}|releases\/tag\/[A-Za-z0-9._-]+)$/.test(u.pathname);
  if (!allowed) throw Error('Public journal: URL outside publication allowlist');
  return value;
}

/** Validate at the build boundary. Unknown fields and unassociated releases fail closed. */
export function parsePublicJournal(input: unknown, log: Changelog): PublicJournal[] {
  const object = (v: unknown, keys: string[]): Record<string, unknown> => {
    if (!v || typeof v !== 'object' || Array.isArray(v) || Object.keys(v).some(k => !keys.includes(k)))
      throw Error('Public journal: expected explicitly allowlisted fields');
    return v as Record<string, unknown>;
  };
  const text = (v: unknown): string => {
    if (typeof v !== 'string' || !v.trim() || v.length > 2000 || /[\x00-\x08\x0b-\x1f]/.test(v)) throw Error('Public journal: invalid text');
    return v;
  };
  const date = (v: unknown): string => {
    const d = text(v);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(d) || !Number.isFinite(Date.parse(d)) || new Date(d).toISOString().slice(0, 10) !== d)
      throw Error('Public journal: invalid date');
    return d;
  };
  if (!Array.isArray(input)) throw Error('Public journal: expected entry array');
  const ids = new Set<string>();
  return input.map(raw => {
    const e = object(raw, ['id', 'version', 'date', 'title', 'result', 'limitations', 'source', 'media']);
    const id = text(e.id), version = text(e.version), shippedOn = date(e.date);
    if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(id) || ids.has(`${version}/${id}`)) throw Error('Public journal: invalid or duplicate entry id');
    ids.add(`${version}/${id}`);
    if (!log.releases.some(r => r.version === version && r.date === shippedOn)) throw Error('Public journal: release version/date not in compiled changelog');
    const source = object(e.source, ['url', 'commit', 'capturedOn', 'environment']);
    if (!/^[a-f0-9]{40}$/.test(text(source.commit))) throw Error('Public journal: exact source commit required');
    if (!['historical-test', 'isolated-test', 'production'].includes(text(source.environment))) throw Error('Public journal: invalid capture environment');
    const media = object(e.media, ['kind', 'url', 'poster', 'alt', 'status']);
    if (!['image', 'video'].includes(text(media.kind)) || !['available', 'retired'].includes(text(media.status))) throw Error('Public journal: invalid media kind/status');
    if (media.kind === 'video' && media.status === 'available' && !media.poster) throw Error('Public journal: video needs a poster');
    return { id, version, date: shippedOn, title: text(e.title), result: text(e.result), limitations: text(e.limitations),
      source: { url: publicUrl(source.url, false), commit: text(source.commit), capturedOn: date(source.capturedOn), environment: source.environment as PublicJournal['source']['environment'] },
      media: { kind: media.kind as 'image' | 'video', url: publicUrl(media.url, true), ...(media.poster ? { poster: publicUrl(media.poster, true) } : {}), alt: text(media.alt), status: media.status as 'available' | 'retired' } };
  });
}

function renderJournal(e: PublicJournal): string {
  const id = `${releaseId(e.version)}-journal-${e.id}`, esc = escapeHtml, m = e.media;
  const environment = { 'historical-test': 'Historical test capture', 'isolated-test': 'Isolated test capture', production: 'Production capture' }[e.source.environment];
  const media = m.status === 'retired' ? '<p>Media retired or unavailable. The release notes and provenance remain available.</p>'
    : m.kind === 'video'
      ? `<video controls preload="none" playsinline poster="${esc(m.poster!)}" aria-label="${esc(m.alt)}"><source src="${esc(m.url)}" type="video/mp4">Video playback is unavailable.</video>`
      : `<img src="${esc(m.url)}" alt="${esc(m.alt)}" loading="lazy" decoding="async">`;
  return `<details class="cl-journal" id="${esc(id)}"><summary>${esc(e.title)} <span>View journal</span></summary>
    <article aria-label="${esc(e.title)}"><h4><a href="#${esc(id)}">${esc(e.title)}</a></h4><p>${esc(e.result)}</p>
    <p class="cl-provenance">Released in ${esc(e.version)} · ${esc(e.date)}. ${environment} · ${esc(e.source.capturedOn)} · source <a href="${esc(e.source.url)}">${esc(e.source.commit.slice(0, 12))}</a>.</p>
    <figure>${media}<figcaption>${esc(m.alt)}${m.kind === 'image' ? ' Still image; does not demonstrate motion.' : ''}</figcaption></figure>
    <p class="cl-limits">${esc(e.limitations)}</p><p>If media cannot load, use the release notes and source above; <a href="${esc(e.source.url)}">report a missing proof link with this entry id</a>: <code>${esc(id)}</code>.</p>
    <a href="#${esc(releaseId(e.version))}">← Back to release ${esc(e.version)}</a></article></details>`;
}

/** #8288: /changelog shows the newest releases in full, at most RECENT of them and only while their text stays within
 *  RECENT_BYTES (one release, 0.169, is 88 KB alone), so the page stays well under 100 KB; every release is also on its
 *  month's archive page. */
export const RECENT = 20, RECENT_BYTES = 64_000;
const MONTH = new Intl.DateTimeFormat('en', { year: 'numeric', month: 'long', timeZone: 'UTC' });
/** `2026-10` → `October 2026`. */
export const monthName = (month: string) => { const t = Date.parse(month + '-01T00:00:00Z'); return Number.isNaN(t) ? month : MONTH.format(t); };
/** A release's archive page: the month of its date, `YYYY-MM`. */
export const monthOf = (date: string) => date.slice(0, 7);
/** The months that have releases, newest first, as CHANGELOG.md lists them. */
export const archiveMonths = (log: Changelog) => [...new Set(log.releases.map((r) => monthOf(r.date)))];

/** One release's section: its anchor, date, groups, paragraphs and any reviewed journal entries. */
export function renderRelease(r: ChangelogRelease, journal: PublicJournal[] = []): string {
  const out: string[] = [], id = releaseId(r.version);
  out.push(`<section class="cl-release" id="${escapeHtml(id)}" aria-labelledby="${escapeHtml(id)}-h">`);
  out.push(`<h2 id="${escapeHtml(id)}-h"><a class="cl-v" href="#${escapeHtml(id)}">${escapeHtml(r.version)}</a> <time datetime="${escapeHtml(r.date)}">${escapeHtml(longDate(r.date))}</time></h2>`);
  out.push('<div class="cl-body">');
  for (const b of r.blocks) {
    if (b.kind === 'text') { out.push(`<p class="cl-note">${inline(b.text)}</p>`); continue; }
    if (b.title) out.push(`<h3>${escapeHtml(b.title)}</h3>`);
    out.push(`<ul>${b.items.map((i) => `<li>${inline(i)}</li>`).join('')}</ul>`);
  }
  for (const e of journal.filter(e => e.version === r.version)) out.push(renderJournal(e));
  out.push('</div></section>');
  return out.join('\n');
}

/** #8288: how many of the newest releases /changelog shows: at most RECENT, while their sections stay within
 *  RECENT_BYTES, and always the newest one. The Markdown twin shows the same releases. */
export function recentCount(log: Changelog): number {
  const bytes = (t: string) => new TextEncoder().encode(t).length;
  let n = 0, total = 0;
  for (const r of log.releases.slice(0, RECENT)) { total += bytes(renderRelease(r)); if (n && total > RECENT_BYTES) break; n++; }
  return n;
}

/**
 * The page's body content (inside <main>), newest first. With no `month`: /changelog, the newest releases in full
 * (`recentCount`), then the archive: each month's page, and every older release by name, each link carrying the
 * release's own anchor (`id="v0.105"`), so an old link to /changelog#v0.105 lands one click from it and the launcher's
 * feed still finds every shipped release here (#6353). With `month`: that month's archive page, every release of it in full.
 */
export function renderChangelog(log: Changelog, { home, journal = [], month }: { home: string; journal?: PublicJournal[]; month?: string }): string {
  const out: string[] = [], months = archiveMonths(log), page = `${home}changelog`;
  const recent = recentCount(log), shown = month === undefined ? log.releases.slice(0, recent) : log.releases.filter((r) => monthOf(r.date) === month);
  if (month === undefined) {
    out.push(`<nav class="cl-nav"><a href="${escapeHtml(home)}">← Worlds</a></nav>`);
    out.push(`<header class="cl-head"><h1>Changelog</h1><p>What changed in Souls, release by release. Newest first: the latest ${shown.length} releases here, every earlier one in <a href="#archive">the archive</a>.</p></header>`);
  } else {
    out.push(`<nav class="cl-nav"><a href="${escapeHtml(page)}">← Changelog</a></nav>`);
    out.push(`<header class="cl-head"><h1>Changelog: ${escapeHtml(monthName(month))}</h1><p>Every release of ${escapeHtml(monthName(month))}, newest first. The latest releases are on <a href="${escapeHtml(page)}">the changelog</a>.</p></header>`);
  }
  for (const r of shown) out.push(renderRelease(r, journal));
  const others = months.filter((m) => m !== month);
  if (others.length) {
    out.push('<section class="cl-release cl-archive" id="archive" aria-labelledby="archive-h"><h2 id="archive-h">Archive</h2><div class="cl-body">');
    for (const m of others) {
      const link = `${page}/${m}`, older = month === undefined ? log.releases.slice(recent).filter((r) => monthOf(r.date) === m) : [];
      out.push(`<h3><a href="${escapeHtml(link)}">${escapeHtml(monthName(m))}</a></h3>`);
      if (older.length) out.push(`<p class="cl-older">${older.map((r) => `<a id="${escapeHtml(releaseId(r.version))}" href="${escapeHtml(`${link}#${releaseId(r.version)}`)}">${escapeHtml(r.version)}</a>`).join(' · ')}</p>`);
    }
    out.push('</div></section>');
  }
  // closing notes (## Earlier) follow the oldest release: on its month's page, or here while every release is here
  if (month === undefined ? shown.length === log.releases.length : month === months.at(-1))
    for (const n of log.notes) out.push(`<section class="cl-release cl-end"><h2>${escapeHtml(n.title)}</h2><div class="cl-body">${n.text.map((t) => `<p class="cl-note">${inline(t)}</p>`).join('')}</div></section>`);
  return out.join('\n');
}

/**
 * #8288: the Markdown twins: `changelog.md`, the twin of /changelog (CHANGELOG.md's own intro, the same newest releases
 * as the page (`recentCount`) and the archive's months), and `changelog/<YYYY-MM>.md` for each month's page. Release
 * sections are CHANGELOG.md's own text, unchanged; closing notes (`## Earlier`) go with the oldest month.
 */
export function changelogMarkdown(md: string, base: string): Map<string, string> {
  const text = md.replace(/\r\n?/g, '\n'), at = text.search(/^## /m);
  const intro = at < 0 ? text : text.slice(0, at), parts = at < 0 ? [] : text.slice(at).split(/^(?=## )/m);
  const releases = parts.flatMap((p) => { const m = RELEASE.exec(p.split('\n', 1)[0]!.trimEnd()); return m ? [{ month: monthOf(m[2]!), version: m[1]!, text: p.trimEnd() }] : []; });
  const notes = parts.filter((p) => !RELEASE.test(p.split('\n', 1)[0]!.trimEnd())).map((p) => p.trimEnd());
  if (!releases.length) throw Error('CHANGELOG.md: no release headings ("## <version> (<YYYY-MM-DD>)"), so the changelog page would be empty');
  const months = [...new Set(releases.map((r) => r.month))], home = base.endsWith('/') ? base : base + '/', out = new Map<string, string>();
  const recent = recentCount(parseChangelog(text));
  const list = (skip?: string) => months.filter((m) => m !== skip).map((m) => {
    const of = releases.filter((r) => r.month === m);
    return `- [${monthName(m)}](${home}changelog/${m}.md): ${of.length === 1 ? of[0]!.version : `${of.at(-1)!.version} to ${of[0]!.version}`}`;
  });
  out.set('changelog.md', [intro.trimEnd(), ...releases.slice(0, recent).map((r) => r.text),
    `## Archive\n\nEvery earlier release, one page a month:\n\n${list().join('\n')}`].join('\n\n') + '\n');
  for (const m of months) {
    const others = list(m);
    out.set(`changelog/${m}.md`, [`# Changelog: ${monthName(m)}\n\nEvery release of ${monthName(m)}, newest first. The latest releases are in [the changelog](${home}changelog.md).`,
      ...releases.filter((r) => r.month === m).map((r) => r.text), ...(m === months.at(-1) ? notes : []),
      ...(others.length ? [`## Archive\n\n${others.join('\n')}`] : [])].join('\n\n') + '\n');
  }
  return out;
}

/**
 * Fills changelog.html's `<!--changelog-->` slot; `base` is Vite's (`/` or `/worlds/`), so "Worlds" goes to this build's
 * list. With `month` (#8288), that month's archive page, served at <base>changelog/<YYYY-MM>: its own title and canonical.
 */
export function changelogHtml(template: string, md: string, base: string, publicInput: unknown = [], month?: string): string {
  if (!template.includes('<!--changelog-->')) throw Error('changelog.html: no <!--changelog--> slot');
  const home = base.endsWith('/') ? base : base + '/';
  const log = parseChangelog(md), journal = parsePublicJournal(publicInput, log);
  if (month !== undefined && !archiveMonths(log).includes(month)) throw Error(`changelog: no release in ${month}`);
  const page = template.replace('<!--changelog-->', () => renderChangelog(log, { home, journal, month }));
  if (month === undefined) return page;
  const title = `Changelog: ${monthName(month)} · Souls`;
  return page.replaceAll('https://soul.game/changelog"', `https://soul.game/changelog/${month}"`)
    .replace(/<title>[^<]*<\/title>/, `<title>${escapeHtml(title)}</title>`).replace(/(<meta property="og:title" content=")[^"]*"/, `$1${escapeHtml(title)}"`);
}
