// The proposed OS adapter was withdrawn after independent review found an
// active-turn race. Refuse before reading a fixture or touching its scheduler.
// Closed-lid acceptance remains open until a concrete adapter is proved safe.
export function lidAdapter() {
  throw Object.assign(new Error('Closed-lid control is unsupported: safe scheduler exclusion and restoration are not yet proved.'), { code: 'away-offline-unsupported' });
}
