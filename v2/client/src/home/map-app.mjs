// #6110 (K45): the dashboard's overhead map of one Soul, drawn on a canvas from its own client's copy (`map-read.mjs`):
// its body, the Souls near it and the named places. It asks the page every few seconds while the page is in front, so
// it moves as the copy moves. A click names what is under it by id and name, for `find` and `inspect`.
// The map shows ZOOM of its radius up and down from the Soul; a wide page shows more of it to each side.
const EVERY_MS = 3000, HEIGHT = 420, ZOOM = 0.6, INK = '#25372e', MUTED = '#687466';
const views = new Map(); // soul → its view, the newest mount
let timer = null;

const style = (e, s) => { Object.assign(e.style, s); return e; };
const when = (v) => { const d = new Date(v); return Number.isFinite(d.getTime()) ? d.toLocaleTimeString(undefined, { timeStyle: 'medium' }) : 'an unknown time'; };

/** What the line above the map says of where its copy came from. */
export function sourceLine(d) {
  if (!d || d.ok === false) return { text: 'The map could not be read from this computer.', warn: true };
  if (d.source === 'client' && d.connected) return { text: `Live, from its client's copy · ${when(d.readAt)}`, warn: false };
  if (d.source === 'client') return { text: `Its client is not connected to its world: this is its last known copy · ${when(d.readAt)}`, warn: true };
  const older = d.older ? ' Its client is older than this page and gives no map; it will after its next restart.' : '';
  if (d.source === 'saved') return { text: `${d.running ? 'From its client now: no map.' : 'Its client is not running.'} This is the last known copy, kept ${new Date(d.readAt).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })}.${older}`, warn: true };
  return { text: `No map yet: ${d.running ? 'its client gave none' : 'its client is not running'} and no copy was kept on this computer.${older}`, warn: true };
}

/** Whether point `[x, z]` is inside polygon `pts`. */
function inside(pts, x, z) {
  let yes = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, zi] = pts[i], [xj, zj] = pts[j];
    if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) yes = !yes;
  }
  return yes;
}
const area = (pts) => Math.abs(pts.reduce((s, [x, z], k) => { const [x2, z2] = pts[(k + 1) % pts.length]; return s + x * z2 - x2 * z; }, 0)) / 2;

function draw(v) {
  const { canvas, data } = v, map = data?.map, ratio = window.devicePixelRatio || 1, w = canvas.clientWidth || 600;
  canvas.width = Math.round(w * ratio); canvas.height = Math.round(HEIGHT * ratio);
  const g = canvas.getContext('2d');
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  g.fillStyle = '#eef1e8'; g.fillRect(0, 0, w, HEIGHT);
  v.hits = [];
  if (!map?.me) {
    g.fillStyle = MUTED; g.font = '14px ui-sans-serif, system-ui, sans-serif'; g.textAlign = 'center';
    g.fillText(map ? 'Its body is not in the world yet: nothing to centre the map on.' : 'Nothing to draw yet.', w / 2, HEIGHT / 2);
    return;
  }
  const [cx, cz] = map.me.at, scale = (Math.min(w, HEIGHT) / 2 - 16) / (map.radius * ZOOM);
  const px = ([x, z]) => [w / 2 + (x - cx) * scale, HEIGHT / 2 + (z - cz) * scale];
  v.toWorld = (sx, sy) => [cx + (sx - w / 2) / scale, cz + (sy - HEIGHT / 2) / scale];
  // Places: their outlines, the larger under the smaller, each named at its middle.
  const places = [...map.places].sort((a, b) => area(b.outline) - area(a.outline));
  for (const p of places) {
    g.beginPath();
    p.outline.forEach((q, k) => { const [x, y] = px(q); if (k) g.lineTo(x, y); else g.moveTo(x, y); });
    g.closePath(); g.fillStyle = 'rgba(145,164,139,0.16)'; g.fill(); g.strokeStyle = 'rgba(56,99,75,0.45)'; g.lineWidth = 1; g.stroke();
  }
  // Names nearest first, each only where it overlaps no name drawn before it; a click names any place.
  g.font = '11px ui-sans-serif, system-ui, sans-serif'; g.textAlign = 'center'; g.textBaseline = 'middle';
  const taken = [];
  for (const p of map.places) {
    const [x, y] = px(p.at), half = g.measureText(p.name).width / 2 + 3, box = [x - half, y - 8, x + half, y + 8];
    if (box[0] < 0 || box[2] > w || box[1] < 0 || box[3] > HEIGHT || taken.some((b) => b[0] < box[2] && box[0] < b[2] && b[1] < box[3] && box[1] < b[3])) continue;
    taken.push(box); g.fillStyle = '#3d4b42'; g.fillText(p.name, x, y);
  }
  // A scale bar of a round number of metres.
  const metres = [5, 10, 20, 25, 50, 100].find((m) => m * scale >= 60) ?? 100;
  g.strokeStyle = INK; g.lineWidth = 2; g.beginPath(); g.moveTo(14, HEIGHT - 16); g.lineTo(14 + metres * scale, HEIGHT - 16); g.stroke();
  g.fillStyle = INK; g.textAlign = 'left'; g.fillText(`${metres} m`, 18 + metres * scale, HEIGHT - 16);
  const dot = (s, r, fill, bold) => {
    const [x, y] = px(s.at);
    g.beginPath(); g.arc(x, y, r, 0, 2 * Math.PI); g.fillStyle = fill; g.fill(); g.strokeStyle = '#fffef9'; g.lineWidth = 2; g.stroke();
    g.fillStyle = INK; g.font = `${bold ? '600 13px' : '12px'} ui-sans-serif, system-ui, sans-serif`; g.textAlign = 'left';
    g.lineWidth = 3; g.strokeStyle = '#fffef9'; g.strokeText(s.name, x + r + 4, y); g.fillText(s.name, x + r + 4, y);
    v.hits.push({ x, y, r: r + 6, what: s });
  };
  for (const s of [...map.souls].reverse()) dot(s, 5, '#b6a57a', false);
  dot(map.me, 7, '#38634b', true);
}

function show(v, what, kind) {
  v.info.replaceChildren();
  if (!what) { v.info.textContent = 'Click a Soul or a place on the map for its id.'; return; }
  const strong = document.createElement('strong'); strong.textContent = what.name;
  const id = style(document.createElement('code'), { userSelect: 'all', background: '#e9f0e4', padding: '2px 6px', borderRadius: '4px' }); id.textContent = what.id;
  const use = style(document.createElement('code'), { userSelect: 'all', color: MUTED }); use.textContent = `inspect ${what.id}`;
  v.info.append(strong, ` · ${kind} · id `, id, ' · ', use);
}

function click(v, e) {
  const map = v.data?.map;
  if (!map?.me || !v.toWorld) return;
  const box = v.canvas.getBoundingClientRect(), sx = e.clientX - box.left, sy = e.clientY - box.top;
  const hit = v.hits.map((h) => ({ h, d: Math.hypot(h.x - sx, h.y - sy) })).filter((h) => h.d <= h.h.r).sort((a, b) => a.d - b.d)[0]?.h.what;
  if (hit) return show(v, hit, hit.id === map.me.id ? 'this Soul' : 'a Soul');
  const [x, z] = v.toWorld(sx, sy), place = map.places.filter((p) => p.outline.length >= 3 && inside(p.outline, x, z)).sort((a, b) => area(a.outline) - area(b.outline))[0];
  show(v, place ?? null, place ? `a place (${place.kind})` : '');
}

async function poll(api) {
  if (document.hidden) return;
  for (const [soul, v] of views) {
    if (!v.box.isConnected) { views.delete(soul); continue; }
    try { v.data = await api(`/api/map?soul=${encodeURIComponent(soul)}`); } catch { v.data = { ok: false }; }
    const line = sourceLine(v.data);
    v.line.textContent = line.text; v.line.className = line.warn ? 'warning' : 'muted';
    const m = v.data?.map, more = m ? [m.more?.souls ? `${m.more.souls} more Souls` : '', m.more?.places ? `${m.more.places} more places` : '', m.unplaced ? `${m.unplaced} named places the copy gives no outline for` : ''].filter(Boolean) : [];
    v.note.textContent = m?.me ? `Within ${m.radius} m: ${m.souls.length} other Soul${m.souls.length === 1 ? '' : 's'}, ${m.places.length} place${m.places.length === 1 ? '' : 's'}${more.length ? ` · not drawn: ${more.join(', ')}` : ''}.` : '';
    draw(v);
  }
  if (!views.size) { clearInterval(timer); timer = null; }
}

/** Puts the map of `soul` into `section`; `api(path)` reads the page's own local answers. */
export function mapView(section, soul, api, node) {
  const box = node('div'), canvas = style(document.createElement('canvas'), { width: '100%', height: `${HEIGHT}px`, display: 'block', borderRadius: '8px', border: '1px solid #d7dcd1', cursor: 'crosshair' });
  const line = node('p', 'Reading its map…', 'muted'), note = node('p', '', 'muted'), info = style(node('p'), { fontSize: '14px', minHeight: '1.5em' });
  canvas.setAttribute('role', 'img'); canvas.setAttribute('aria-label', 'Overhead map of this Soul, the Souls near it and the named places');
  box.append(node('h3', 'Map'), line, canvas, note, info);
  section.append(box);
  const v = { box, canvas, line, note, info, data: null, hits: [], toWorld: null };
  canvas.addEventListener('click', (e) => click(v, e));
  show(v, null);
  views.set(soul, v);
  if (!timer) timer = setInterval(() => poll(api), EVERY_MS);
  queueMicrotask(() => poll(api));
}
