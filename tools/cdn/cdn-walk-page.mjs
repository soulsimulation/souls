// The rules cdn-walk.mjs applies to one loaded page: what its asset responses, its asset worker's counter and its cached
// responses say about the CDN. Pure, so a test can name a page (cdn-walk.test.mjs).
const SLUG = '[a-z][a-z0-9-]{0,31}';
const CDN_UPLOAD = new RegExp(`^/w/${SLUG}/assets/([0-9a-f]{64})\\.`);
const ORIGIN_UPLOAD = new RegExp(`^(?:/worlds)?/w/${SLUG}/assets/([0-9a-f]{64})\\.glb$`);
const V2_UPLOAD = new RegExp(`^(?:/worlds)?/w/${SLUG}/v2/uploads/1220([0-9a-f]{64})$`);   // today's engine: by multihash, no extension

/** The sha of a world's own upload the new engine serves at this address, on the page's own site, or undefined. */
export const v2UploadOf = ({ host, pathname, siteHost }) => host === siteHost ? V2_UPLOAD.exec(pathname)?.[1] : undefined;

/** The sha of a world's own upload this response carries, at either engine's address, or undefined. */
export function uploadOf({ host, pathname, cdnHost, siteHost, listed }) {
  const v2 = v2UploadOf({ host, pathname, siteHost }); if (v2) return v2;
  return host === cdnHost ? CDN_UPLOAD.exec(pathname)?.[1] : !listed ? ORIGIN_UPLOAD.exec(pathname)?.[1] : undefined;
}

/** reqs: [{host, path, status, encoding, listed, upload?, v2?, worker?}], worker: the page's __assetWorker, originCache: [{problem?}]. */
export function judgePage({ reqs, worker, originCache = [], cdnHost }) {
  const cdn = reqs.filter((r) => r.host === cdnHost);
  const originListed = reqs.filter((r) => r.host !== cdnHost && r.listed && r.status === 200).map((r) => r.path);
  // A v2 upload comes from the origin by design: counted on its own, never a failure.
  const v2Uploads = reqs.filter((r) => r.v2 && r.status === 200);
  const cdnUploads = cdn.filter((r) => r.upload), originUploads = reqs.filter((r) => r.host !== cdnHost && r.upload && !r.v2 && r.status === 200);
  const tried = new Set(cdnUploads.map((r) => r.upload));
  // The worker's counter covers every GLB it delivered, the world's own uploads too, and those say nothing about the
  // site's models either way. Each upload is one delivery however often it was asked for: the page keeps a model by its sha.
  const shas = (rows) => new Set(rows.filter((r) => r.status === 200).map((r) => r.upload)).size;
  const siteDelivered = (worker?.delivered ?? 0) - shas([...v2Uploads, ...cdnUploads, ...originUploads]);
  const siteCdn = (worker?.cdn ?? 0) - shas(cdnUploads);
  const problems = [
    ...originListed.map((p) => `origin served a CDN-listed asset: ${p}`),
    ...cdn.filter((r) => r.status !== 200).map((r) => `CDN ${r.status}: ${r.path}`),
    // CDN3: a precompressed object reaches Chrome (br over HTTPS) as its stored q11 bytes, never re-encoded.
    ...cdn.filter((r) => r.status === 200 && r.path.startsWith('/assets/br/') && r.encoding !== 'br').map((r) => `CDN br object arrived ${r.encoding ?? 'identity'}: ${r.path}`),
    ...(reqs.some((r) => r.listed) && !cdn.length ? [`listed assets loaded, none from ${cdnHost}`] : []),
    ...(siteDelivered > 0 && siteCdn <= 0 && reqs.some((r) => r.listed && /\.glb$/.test(r.path)) ? [`asset worker delivered ${siteDelivered} site models, 0 from the CDN`] : []),
    ...originUploads.filter((r) => !tried.has(r.upload)).map((r) => `god upload from the origin without a CDN attempt: ${r.path}`),
    ...[...new Set(originCache.filter((r) => r.problem).map((r) => r.problem))],
  ];
  return { cdn, cdnUploads, originUploads, v2Uploads, originListed, problems };
}
