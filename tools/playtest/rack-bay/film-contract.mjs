// The ordinary humanoids are the default. An explicit BODY selection keeps its
// exact admitted revisions; cosmetic look differences never replace admission.
export function filmBodies(catalogue, names, count) {
  if (catalogue == null && names == null) return null;
  const presets = typeof names === 'string' ? names.split(',').map(s => s.trim()) : [];
  if (catalogue?.format !== 'souls/bodies/1' || presets.length !== count || presets.some(p => !p))
    throw Error('film requires an explicit body preset for every visible Soul');
  const bodies = presets.map(preset => {
    const matches = catalogue.bodies?.filter(b => b.preset === preset) ?? [];
    if (matches.length !== 1 || !/^[a-f0-9]{64}$/.test(matches[0].hash)) throw Error('film body preset unavailable');
    return {preset, hash: matches[0].hash};
  });
  if (new Set(bodies.map(b => b.hash)).size !== count) throw Error('film requires distinct BODY revisions');
  return bodies;
}
export function verifyFilmBody(node, body) { return node?.body === body.hash; }
export function filmVideo(stream) {
  const [n, d] = String(stream?.avg_frame_rate).split('/').map(Number), fps = n / d;
  if (!(stream?.width >= 1280 && stream?.height >= 720 && Number.isFinite(fps) && fps > 0))
    throw Error('film requires measured 720p video and frame rate');
  return {width: stream.width, height: stream.height, fps, speed: 1, uncut: true};
}
