// Retain exact public counters/ticks in ignored evidence; never coerce them to Number.
export const evidenceJson = value => JSON.stringify(value, (_key, item) => typeof item === 'bigint' ? {$bigint: String(item)} : item, 2);
