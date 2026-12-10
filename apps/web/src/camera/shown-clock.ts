// #7588: the camera's clock, for every subject (it was a ride's alone, C10). Plain data: no page, no three.js.

/** The camera's clock: the world's time as the page plays it, not the frames' own. The page's clock runs unevenly (it
 *  stops at the end of the part it holds when the next one is late, then runs fast to catch up), and what it draws
 *  moves with it. A camera eased in real time glided on while its subject stood, and was caught up again: on a ride,
 *  half a metre to and fro against the rider about once a second (C10); walking, the jump every 1 to 2 s of #7588.
 *  On this clock the camera stands when the subject does. */
export class ShownClock {
  private at: number | null = null;
  /** `world`: the shown moment, seconds; `real`: seconds since the last frame. The camera's step: the world's, or the
   *  frame's own when the world's time was moved (a seek, a tab that was hidden). Call every frame. */
  step(world: number, real: number): number {
    const d = this.at === null ? real : world - this.at;
    this.at = world;
    return d >= 0 && d <= 0.5 ? d : real;
  }
  reset(): void { this.at = null; }
}
