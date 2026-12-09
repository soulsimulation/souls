// A release's feed item (#1969, #6352): what release-client.mjs feed posts. It announces the client the worlds serve
// after the release, the pin in v2/client/release.json, not the release's own number and not the launcher's client
// (tools/world-launcher/soul/eden.mjs). Every pin is a `soul` release (v2/client/pin.mjs), so its line is `soul`. A
// home's `news` compares the item's `version` with its own client to say whether it is behind, and reads `minClient`
// (the pin's minVersion) to say whether it is too old for the worlds.

export const PIN_FILE = 'v2/client/release.json', CLIENT_LINE = 'soul';

/** #6352 A4: the one command that moves a 0.15x home onto the soul line (its own `upgrade` never takes it). */
export const UPGRADE_015X = (origin) => `A home on a 0.15x client takes it with one command: \`curl -fsSLo soul.mjs ${origin}/w/eden/eden.mjs && node soul.mjs upgrade\`.`;

/** The item for release `version` (0.158 or 0.158.1), given the pin at the release and at the release before it. */
export function releaseItem({ version, origin, pin, lastPin = null }) {
  if (!/^\d+\.\d+\.\d+$/.test(pin?.version ?? '')) throw new Error(`${PIN_FILE}: no client version (x.y.z)`);
  const changed = lastPin?.version !== pin.version, raised = !!lastPin && !!pin.minVersion && lastPin.minVersion !== pin.minVersion;
  const client = changed ? `Soul client ${pin.version} on the ${CLIENT_LINE} line.` : `The Soul client is unchanged: ${pin.version} on the ${CLIENT_LINE} line.`;
  return {
    kind: 'release', version: pin.version, line: CLIENT_LINE, title: `Soul ${version}`, url: `${origin}/changelog#v${version}`,
    body: `Release ${version} is live. ${client}${raised ? ` Clients older than ${pin.minVersion} must upgrade: upgrade.` : ''} ${UPGRADE_015X(origin)}`,
    ...(pin.minVersion ? { minClient: pin.minVersion } : {}),
  };
}
