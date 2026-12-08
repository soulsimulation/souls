// Types of draws.mjs for the page's tests (#6486).
import type { Drawing } from '../../mars/viewer/app/engine-view/activity-poses.ts';

export const OUT: string;
export function drawsOf(): Promise<{ draws: Record<string, Drawing>; refused: { file: string; errors: { path: string; reason: string }[] }[] }>;
export function moduleOf(draws: Record<string, Drawing>): string;
