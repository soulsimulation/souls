import type {Appearance} from '../../apps/web/src/v2-engine/canonical-appearance.ts';
export type AppearanceInput = {world:string;stream:string;facts:string;kinds:string;entries:readonly(string|Uint8Array)[];editKinds:(text:string)=>string};
export function canonicalAppearance(input:AppearanceInput):Appearance;
export function publishCanonicalAppearance(input:{world:string;stream:string;directory?:string;worldDir?:string;pkg:string;out:string;factsFile?:string}):Promise<{file:string;sha256:string;world:string;stream:string;rows:number}>;
export function bindServedAppearance(input:{binding:string;worlds:string;out:string;log?:(line:string)=>void}):Promise<{changed:number}>;
export const WORLD_SOURCE_MAX:number;
export function readSource(file:string,max?:number):Buffer;
