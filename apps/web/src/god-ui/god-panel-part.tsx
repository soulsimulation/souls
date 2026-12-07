// #6356: the God Mode panel as the world page mounts it (LiveWorld.tsx): its own chunk inside its own boundary
// (optional-part.tsx). A failed load is retried once and reported; the world goes on drawing, and the retry shows only
// while God Mode is asked for.
import { FloatRetry, lazyPart } from '../optional-part.tsx';
import { useGod } from './god-store.ts';

function GodRetry(p: { name: string; retry: () => void }) { return useGod().open ? <FloatRetry {...p} /> : null; }
export const GodPanel = lazyPart('God Mode', () => import('../GodPanel.tsx').then((m) => m.GodPanel), GodRetry);
