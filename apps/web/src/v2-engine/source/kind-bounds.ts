// W2 (0.135): the size of each content kind that is a thing (`content/kinds`, `geometry.bounds_mm`; not an activity),
// by kind name. The build fills it (vite.config.ts `kindBounds`); outside the build (tests) it is empty.
export const KIND_BOUNDS: Record<string, number[]> = {};
// The places that say a content kind is a building plan (plan-entry.ts `planPlaces`), by kind name: neither table above
// nor below keeps an entry's own places. The build fills it, as it does the sizes.
export const KIND_PLANS: Record<string, import('../plan-entry.ts').PlanPlaces> = {};
// The content kinds with their own shape (`looks.shape`), as whole entries by kind name, in one data file the build writes
// beside the bundle (vite.config.ts `kindBounds`); null outside the build.
export const KIND_LOOKS_URL: string | null = null;
// Each content kind's state fields a look can read (bool, int, enum: `{lit: [28, 'bool']}`), by kind name, in one data
// file the build writes beside the bundle, for world-state.ts (`setKindFields`): what a thing's fields say of it, named
// by its entry. Null outside the build.
export const KIND_STATE_URL: string | null = null;

/** Entry slot numbers are one-based, in declaration order. A missing posture declares a standing place; it is not
 *  a seat. Public stream slot coordinates take precedence over these entry coordinates when present. */
export type BodySlot = { row: number[]; posture: 'stand' | 'sit' | 'lie' };
export const KIND_SLOTS: Record<string, BodySlot[]> = {};
// #7967: how many bodies may join a content kind's thing at once (the `most` of its links from bodies, summed), by kind
// name, for the kinds more than one may join: Explore lists a place holding one that many join as a gathering
// (named-locations.ts). The build fills it, as it does the sizes.
export const KIND_JOINS: Record<string, number> = {};
// #8371: what each content kind says it is as ground cover (its entry's `ground`: `{cover, palettes}`), by kind name, for
// the page's ground cover (ground-cover-recipe.ts), as the world publishes it with the kind. The build fills it.
export const KIND_COVER: Record<string, { cover: 'plants' | 'ground'; palettes?: string[] }> = {};
