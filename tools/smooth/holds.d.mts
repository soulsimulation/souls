import type { PlayDelay } from '../../apps/web/src/play-delay.ts';
import type { V2Bridge } from '../../apps/web/src/v2-engine/bridge.ts';

export type Arrival = { at: number; m: Parameters<V2Bridge['receive']>[0] };
export type PlayedFrame = { at: number; tick: number; rate: number; held: boolean; delay: number; apart: number; out?: boolean; inHand?: boolean; x?: number | null };
export function play(arrivals: readonly Arrival[], options?: { timerOnly?: boolean; first?: number; frameAt?: number; delay?: number; walker?: boolean; follow?: PlayDelay }): PlayedFrame[];
export function lost(trace: Trace, gap: number, how?: { runs?: number; delay?: number }): { share: number; frames: number; setDowns: number };
