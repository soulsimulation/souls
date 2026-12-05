// Fixture population only: each additional owner uses the existing pairing path.
// No directors, unattended authority or product limits are added here.
const names = ['Alder', 'Birch', 'Cedar', 'Dogwood', 'Elm', 'Fern', 'Grove', 'Hazel', 'Iris', 'Juniper', 'Kestrel', 'Linden', 'Maple', 'Nettle', 'Oak', 'Pine', 'Quince', 'Rowan', 'Spruce', 'Thistle'];

export function fixtureCast(souls = 8) {
  if (!Number.isSafeInteger(souls) || souls < 8) throw Object.assign(Error('Fixture Soul count must be an integer of at least eight.'), { code: 'away-soul-count' });
  return Array.from({ length: souls }, (_, i) => {
    const group = Math.floor(i / 5), suffix = ['one', 'two'][group] ?? String(group + 1);
    const name = names[i] ?? `Fixture ${i + 1}`;
    return { name, label: name.toLowerCase().replaceAll(' ', '-'), homeFolder: `owner-${suffix}`, owner: `away-owner-${suffix}` };
  });
}
