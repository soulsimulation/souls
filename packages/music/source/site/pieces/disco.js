// Disco: Gene's "Disco" sequence from his livecode set, the Disco Hall show's last movement (Disco, Breakdown,
// Crescendo, Decrescendo, Finale), re-implemented note for note from its Strudel code.
//
// How close it is to the original:
// - Every pattern is the original's, transcribed one to one: the same notes, slots, gains, filters, envelopes,
//   pans, LFOs (a Strudel `sine` read at the note's start, on the absolute cycle clock), delays and reverbs. One
//   conductor cycle is one Strudel cycle (one bar), at the show's opening tempo, cps 0.52 x 240 = 124.8 BPM.
// - The quirks are kept: the strings hold each chord for four bars while the bass changes root every bar; the
//   cowbell's `every(4, struct("~ cb ~ cb"))` leaves bar 4n silent (its struct finds no onset); `/4` and `/8` parts
//   wait for their boundary; `hush` and `stop` let sounding notes ring out; the finale's stack retriggers every bar.
// - Each note goes through superdough's own chain (Strudel 1.0's audio engine), rebuilt from Web Audio nodes in
//   Tone's context: oscillator, x0.3, linear ADSR (superdough's getADSRValues defaults), gain (default 0.8), 12 dB
//   lowpass with Q = lpq, the shape waveshaper (its formula), stereo panner, then sends to a feedback delay and a
//   noise-burst convolution reverb per orbit (reverbGen: -60 dB at roomsize seconds, 0.1 s fade-in, lowpass
//   15 kHz to 1 kHz).
// - The difference: the original's drums are TR-909 and TR-707 samples. The engine ships no samples, so this file
//   synthesises a 909 kick, clap, open and closed hat and ride, and a 707 cowbell, once, into buffers that play like
//   samples (whole, with superdough's sample envelope).
// - The timing: the show was stepped by hand, so section lengths are chosen here: each change lands on a bar line,
//   build steps last 2-8 bars, and the arc fills one 240 s render ending on the finale's tail. The show's crescendo
//   also raised the tempo (cps 0.56, 0.6, 0.65); here the tempo stays at 0.52 throughout (Gene, 16 Dec: one tempo,
//   so the piece sits in the world's background), so the crescendo is the parts' own build. The finale hits three
//   times so its ring-out fits the render.
(function () {
  "use strict";

  // ---------- notes and signals ----------
  const PC = { c: 0, d: 2, e: 4, f: 5, g: 7, a: 9, b: 11 };
  const midi = (n) => {
    const m = /^([a-g])(b|#)?(-?\d)$/.exec(n);
    return 12 * (Number(m[3]) + 1) + PC[m[1]] + (m[2] === "b" ? -1 : m[2] === "#" ? 1 : 0);
  };
  const notes = (s) => s.split(/\s+/).map((x) => (x === "~" ? null : midi(x)));
  // Strudel's sine.range(lo, hi), sped up by k (slow(8) is k = 1/8), at absolute cycle t
  const sine = (t, lo, hi, k = 1) => lo + (hi - lo) * (Math.sin(2 * Math.PI * t * k) + 1) / 2;

  // ---------- the parts (a = absolute Strudel cycle) ----------
  // An event: { pos (cycles in the bar), dur (cycles), note (midi or drum voice), p (superdough params) }
  const each = (slots, fn) => slots.flatMap((x, i) => (x === null || x === undefined ? [] : [fn(x, i, i / slots.length)]));
  const hit = (s, positions, p) => positions.map((pos) => ({ pos, dur: 0, note: s, p: { s, ...p } }));
  const q4 = [0, 0.25, 0.5, 0.75], half = [0, 0.5], back = [0.25, 0.75], offs = [0.125, 0.375, 0.625, 0.875];
  const e8 = [0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875];
  const hats16 = (a, gains, p, pan) => Array.from({ length: 16 }, (_, i) => ({ pos: i / 16, dur: 0, note: "hh",
    p: { s: "hh", gain: gains[i % 4], pan: pan(a + i / 16), ...p } }));

  // Disco (the scene): drums, bass, strings, wah, clav, shimmer
  const DRUMS_A = (a) => [
    ...hit("bd", q4, { gain: 0.82, shape: 0.2, cutoff: 3000 }),
    ...hit("cp", back, { gain: 0.55, room: 0.35, delay: 0.12, delaytime: 0.25, delayfeedback: 0.15 }),
    ...hit("oh", offs, { gain: 0.42, pan: 0.55, cutoff: 5000 }),
    ...hats16(a, [0.45, 0.15, 0.3, 0.12], { cutoff: 6000, room: 0.1 }, (t) => sine(t, 0.4, 0.6, 1 / 7)),
    ...(a % 4 ? hit("cb", [0.875], { gain: 0.3, pan: 0.7 }) : []),
  ];
  const ROOTS = ["c", "f", "ab", "g"];
  const rootOct = (a, pattern) => notes(pattern.replace(/R/g, ROOTS[a % 4]));
  const bass = (a, pattern, clip, p, cutoffAt, detunes = [0]) => {
    const slots = rootOct(a, pattern);
    return each(slots, (n, i, pos) => detunes.map((d) => ({ pos, dur: clip / slots.length, note: n + d,
      p: { wave: "sawtooth", ...p, ...(cutoffAt ? { cutoff: cutoffAt(a + pos) } : {}) } }))).flat();
  };
  const BASS_ENV = { attack: 0.005, decay: 0.12, sustain: 0.3, release: 0.1 };
  const BASS_A = (a) => bass(a, "R2 R3 R2 R3", 0.8, { shape: 0.35, ...BASS_ENV, gain: 0.72, room: 0.15, orbit: 3 },
    (t) => sine(t, 400, 1800, 1 / 8));
  const CH7 = [["c4", "eb4", "g4", "bb4"], ["f4", "ab4", "c5", "eb5"], ["ab3", "c4", "eb4", "g4"], ["g3", "bb3", "d4", "f4"]];
  // note("<chord ...>/n").add(note(detunes)): one chord every n bars, each note stacked at the detunes
  const pad = (a, every, chords, detunes, wave, p, cutoffAt) => {
    if (a % every) return [];
    const chord = chords[Math.floor(a / every) % chords.length];
    const cutoff = cutoffAt ? { cutoff: cutoffAt(a) } : {};
    return chord.flatMap((n) => detunes.map((d) => ({ pos: 0, dur: every, note: midi(n) + d, p: { wave, ...p, ...cutoff } })));
  };
  const STR_A = (a) => pad(a, 4, CH7, [0, 0.08, -0.06], "sawtooth",
    { attack: 0.15, release: 1.2, gain: 0.3, room: 0.6, roomsize: 6, orbit: 4 }, (t) => sine(t, 800, 3500, 1 / 16));
  const WAH_NOTES = [["c4", "~", "eb4", "~"], ["~", "f4", "~", "ab4"], ["~", "g4", "eb4", "~"], ["g4", "~", "f4", "~"]];
  const line = (a, table, wave, p, at = {}) => {
    const slots = table[a % table.length].map((x) => (x === "~" ? null : midi(x)));
    return each(slots, (n, i, pos) => {
      const t = a + pos, mods = {};
      for (const k in at) mods[k] = at[k](t);
      return { pos, dur: 1 / slots.length, note: n, p: { wave, ...p, ...mods } };
    });
  };
  const WAH_A = (a) => line(a, WAH_NOTES, "square",
    { attack: 0.003, decay: 0.25, sustain: 0.08, release: 0.15, gain: 0.38, delay: 0.2, delaytime: 0.25, delayfeedback: 0.2, room: 0.4, roomsize: 3, orbit: 5 },
    { cutoff: (t) => sine(t, 600, 4000, 2), resonance: (t) => sine(t, 3, 12, 1 / 4), pan: (t) => sine(t, 0.3, 0.7, 1 / 5) });
  const CLAV_NOTES = [["c5", "~", "c5", "eb5", "~", "c5", "~", "~"], ["f5", "~", "f5", "ab5", "~", "f5", "~", "~"],
    ["ab4", "~", "ab4", "c5", "~", "ab4", "~", "~"], ["g4", "~", "bb4", "d5", "~", "g4", "~", "~"]];
  const CLAV_A = (a) => line(a, CLAV_NOTES, "square",
    { cutoff: 2800, attack: 0.001, decay: 0.08, sustain: 0, release: 0.05, gain: 0.32, delay: 0.15, delaytime: 0.125, delayfeedback: 0.25, room: 0.3, orbit: 6 },
    { pan: (t) => sine(t, 0.35, 0.65, 3) });
  const SHIM3 = [["c5", "eb5", "g5"], ["f5", "ab5", "c6"], ["ab4", "c5", "eb5"], ["g4", "bb4", "d5"]];
  const SHIM_A = (a) => pad(a, 8, SHIM3, [0, 0.05], "triangle",
    { attack: 2, release: 4, gain: 0.12, room: 0.85, roomsize: 10, orbit: 7 }, (t) => sine(t, 1200, 4000, 1 / 32));

  // Breakdown: from the kick alone back to the scene
  const BD_1 = () => hit("bd", half, { gain: 0.4, cutoff: 800, shape: 0.1 });
  const BD_2 = () => [...hit("bd", half, { gain: 0.5, cutoff: 1200, shape: 0.15 }), ...hit("hh", e8, { gain: 0.15, cutoff: 3000 })];
  const BD_3 = () => [...hit("bd", q4, { gain: 0.55, cutoff: 1500, shape: 0.15 }), ...hit("hh", e8, { gain: 0.2, cutoff: 4000 })];
  const BD_4 = () => [...hit("bd", q4, { gain: 0.65, cutoff: 2500, shape: 0.2 }), ...hit("cp", back, { gain: 0.35, room: 0.2 }),
    ...hit("hh", e8, { gain: 0.28, cutoff: 5000 })];
  const BASS_B1 = (a) => bass(a, "R2 R3 R2 R3", 1, { cutoff: 400, shape: 0.3, ...BASS_ENV, gain: 0.35 });
  const BASS_B2 = (a) => bass(a, "R2 R3 R2 R3", 1, { cutoff: 900, shape: 0.35, ...BASS_ENV, gain: 0.55 });
  const STR_B = (a) => pad(a, 4, CH7, [0, 0.08, -0.06], "sawtooth",
    { cutoff: 1800, attack: 0.15, release: 1.2, gain: 0.2, room: 0.4, roomsize: 4, orbit: 4 });
  const WAH_B = (a) => line(a, WAH_NOTES, "square",
    { resonance: 6, attack: 0.003, decay: 0.25, sustain: 0.08, release: 0.15, gain: 0.2, delay: 0.15, delaytime: 0.25, delayfeedback: 0.15, orbit: 5 },
    { cutoff: (t) => sine(t, 600, 2500, 2) });

  // Crescendo: three steps up in tempo, every part a notch hotter, the riser on the last
  const DRUMS_C1 = (a) => [
    ...hit("bd", q4, { gain: 0.88, shape: 0.25, cutoff: 4000 }),
    ...hit("cp", back, { gain: 0.62, room: 0.4, delay: 0.1, delaytime: 0.2, delayfeedback: 0.18 }),
    ...hit("oh", offs, { gain: 0.5, pan: 0.55, cutoff: 6000 }),
    ...hats16(a, [0.55, 0.2, 0.4, 0.18], { cutoff: 8000, room: 0.12 }, (t) => sine(t, 0.3, 0.7, 1 / 5)),
    ...hit("cb", [0.875], { gain: 0.38, pan: 0.6 }), // every(2, struct(8 slots)) keeps the last eighth either way
  ];
  const BASS_C1 = (a) => bass(a, "R2 R3 R2 R3", 0.85,
    { shape: 0.4, attack: 0.003, decay: 0.1, sustain: 0.4, release: 0.08, gain: 0.78, room: 0.2, orbit: 3 }, (t) => sine(t, 600, 2800, 1 / 4));
  const STR_C1 = (a) => pad(a, 4, CH7, [0, 0.1, -0.08, 0.15], "sawtooth",
    { attack: 0.1, release: 1.5, gain: 0.38, room: 0.7, roomsize: 8, orbit: 4 }, (t) => sine(t, 1200, 5000, 1 / 8));
  const BASS_C2 = (a) => bass(a, "R2 R3 R2 R3 R2 R3 R2 R3", 0.9,
    { shape: 0.45, attack: 0.002, decay: 0.08, sustain: 0.5, release: 0.06, gain: 0.82, room: 0.2, orbit: 3 }, (t) => sine(t, 800, 3500, 1 / 3));
  const CLAV_C2 = (a) => line(a, [["c5", "~", "c5", "eb5", "~", "c5", "eb5", "~"], ["f5", "~", "f5", "ab5", "~", "f5", "ab5", "~"],
    ["ab4", "~", "ab4", "c5", "~", "ab4", "c5", "~"], ["g4", "~", "bb4", "d5", "~", "g4", "bb4", "~"]], "square",
    { cutoff: 4500, attack: 0.001, decay: 0.06, sustain: 0, release: 0.04, gain: 0.4, delay: 0.12, delaytime: 0.1, delayfeedback: 0.3, room: 0.35, orbit: 6 },
    { pan: (t) => sine(t, 0.25, 0.75, 4) });
  const WAH_C2 = (a) => line(a, [["c4", "eb4", "c4", "eb4"], ["f4", "ab4", "f4", "ab4"], ["g4", "eb4", "g4", "eb4"], ["g4", "f4", "g4", "f4"]], "square",
    { attack: 0.002, decay: 0.2, sustain: 0.1, release: 0.12, gain: 0.42, delay: 0.18, delaytime: 0.2, delayfeedback: 0.22, room: 0.5, roomsize: 4, orbit: 5 },
    { cutoff: (t) => sine(t, 800, 6000, 3), resonance: (t) => sine(t, 5, 15, 1 / 2), pan: (t) => sine(t, 0.2, 0.8, 1 / 3) });
  const SHIM_C2 = (a) => pad(a, 4, [["c5", "eb5", "g5", "bb5"], ["f5", "ab5", "c6", "eb6"], ["ab4", "c5", "eb5", "g5"], ["g4", "bb4", "d5", "f5", "a5"]],
    [0, 0.06, 12], "triangle", { attack: 1, release: 3, gain: 0.2, room: 0.9, roomsize: 12, orbit: 7 }, (t) => sine(t, 2000, 7000, 1 / 16));
  const DRUMS_C3 = (a) => [
    ...hit("bd", q4, { gain: 0.92, shape: 0.3, cutoff: 5000 }),
    ...hit("cp", back, { gain: 0.7, room: 0.45, delay: 0.08, delaytime: 0.15, delayfeedback: 0.2 }),
    ...e8.map((pos) => ({ pos, dur: 0, note: "oh", p: { s: "oh", gain: 0.35, pan: sine(a + pos, 0.3, 0.7, 2), cutoff: 7000 } })),
    ...hats16(a, [0.6, 0.25, 0.5, 0.2], { cutoff: 10000, room: 0.15 }, (t) => sine(t, 0.2, 0.8, 1 / 3)),
    ...hit("cb", q4, { gain: 0.35, pan: 0.65 }),
    ...hit("ride", [0.5], { gain: 0.3, pan: 0.4 }),
  ];
  const BASS_C3 = (a) => bass(a, "R2 R3 R2 R3 R2 R3 R2 R3", 0.95,
    { shape: 0.5, attack: 0.001, decay: 0.06, sustain: 0.6, release: 0.04, gain: 0.88, room: 0.2, orbit: 3 }, (t) => sine(t, 1000, 5000, 1 / 2), [0, 0.04]);
  const STR_C3 = (a) => pad(a, 4, [["c4", "eb4", "g4", "bb4", "c5"], ["f4", "ab4", "c5", "eb5", "f5"], ["ab3", "c4", "eb4", "g4", "ab4"], ["g3", "bb3", "d4", "f4", "g4"]],
    [0, 0.12, -0.1, 0.18, -0.14], "sawtooth", { attack: 0.08, release: 2, gain: 0.42, room: 0.8, roomsize: 10, orbit: 4 }, (t) => sine(t, 2000, 8000, 1 / 4));
  const RISE = notes("c4 d4 eb4 f4 g4 ab4 bb4 c5 d5 eb5 f5 g5 ab5 bb5 c6 d6");
  const RISER = (a) => [0, 0.5].map((pos) => ({ pos, dur: 0.5, note: RISE[(a % 8) * 2 + pos * 2],
    p: { wave: "sawtooth", cutoff: sine(a + pos, 1500, 9000, 1 / 8), attack: 0.01, decay: 0.3, sustain: 0.2, release: 0.2, gain: 0.25,
      delay: 0.2, delaytime: 0.15, delayfeedback: 0.35, room: 0.7, roomsize: 8, orbit: 2 } }));

  // Decrescendo and finale
  const WAH_D1 = (a) => line(a, [["c4", "~", "~", "~"], ["~", "f4", "~", "~"], ["~", "~", "eb4", "~"], ["g4", "~", "~", "~"]], "square",
    // no roomsize in the original: orbit 5's reverb keeps the size the crescendo's wah gave it (4)
    { cutoff: 1200, resonance: 4, attack: 0.003, decay: 0.3, sustain: 0.05, release: 0.2, gain: 0.2, room: 0.5, roomsize: 4, orbit: 5 });
  const DRUMS_D2 = () => [...hit("bd", q4, { gain: 0.75, shape: 0.2, cutoff: 2500 }), ...hit("cp", back, { gain: 0.45, room: 0.5 })];
  const BASS_D3 = (a) => { // note("<c2 ~ ~ ~ f2 ~ ~ ~ ab2 ~ ~ ~ g2 ~ ~ ~>"): one slot per bar, default synth envelope
    const n = notes("c2 ~ ~ ~ f2 ~ ~ ~ ab2 ~ ~ ~ g2 ~ ~ ~")[a % 16];
    return n === null ? [] : [{ pos: 0, dur: 1, note: n, p: { wave: "sawtooth", cutoff: 600, shape: 0.2, gain: 0.45 } }];
  };
  const STR_D3 = (a) => pad(a, 8, [["c4", "eb4", "g4"], ["f4", "ab4", "c5"], ["ab3", "c4", "eb4"], ["g3", "bb3", "d4"]], [0, 0.08], "sawtooth",
    { cutoff: 1200, attack: 0.3, release: 2, gain: 0.15, room: 0.8, roomsize: 10, orbit: 4 });
  const DRUMS_D4 = () => hit("bd", half, { gain: 0.5, cutoff: 1500, shape: 0.1 });
  const STR_D5 = (a) => pad(a, 8, [["c3", "eb3", "g3", "bb3", "c4", "eb4", "g4", "bb4", "c5"]], [0, 0.06, -0.04, 0.1, -0.08, 0.12], "sawtooth",
    { attack: 0.5, release: 6, gain: 0.35, room: 0.95, roomsize: 14, orbit: 4 }, (t) => sine(t, 400, 6000, 1 / 8));
  // stack(bd, cp, chord) every bar. cp and chord share orbit 1, whose reverb the chord's roomsize 14 wins.
  const FINALE_HIT = () => [...hit("bd", [0], { gain: 1, shape: 0.4, cutoff: 5000 }), ...hit("cp", [0], { gain: 0.8, room: 0.8, roomsize: 14 })];
  const FINALE_CHORD = () => notes("c2 c3 g3 c4 eb4 g4 bb4 c5 eb5 g5").map((n) => ({ pos: 0, dur: 1, note: n,
    p: { wave: "sawtooth", cutoff: 4000, shape: 0.3, attack: 0.001, release: 8, gain: 0.5, room: 0.95, roomsize: 14 } }));

  // ---------- the running order ----------
  // [bar, cps, label, changes]: a change sets a track to a part, or stops it (null); "hush" stops them all.
  // Bars are counted from the start of the piece; the absolute Strudel cycle is bar + OFFSET, chosen so the strings
  // enter on C minor, the riser starts its 8-bar climb on its first note and the decrescendo's bass lands on C.
  const OFFSET = 24, LOOP = 128;
  const STEPS = [
    [0, 0.52, "Disco · drums", { hush: true, drums: DRUMS_A }],
    [4, 0.52, "Disco · bass", { bass: BASS_A }],
    [8, 0.52, "Disco · strings", { strings: STR_A }],
    [12, 0.52, "Disco · wah", { wah: WAH_A }],
    [16, 0.52, "Disco · clav", { clav: CLAV_A }],
    [24, 0.52, "Disco · shimmer, all in", { shimmer: SHIM_A }],
    [40, 0.52, "Breakdown · the kick alone", { hush: true, drums: BD_1 }],
    [42, 0.52, "Breakdown · hats", { drums: BD_2 }],
    [44, 0.52, "Breakdown · bass under the filter", { bass: BASS_B1 }],
    [48, 0.52, "Breakdown · kick on the beat", { drums: BD_3 }],
    [50, 0.52, "Breakdown · four on the floor", { drums: BD_4 }],
    [52, 0.52, "Breakdown · the bass opens", { bass: BASS_B2 }],
    [56, 0.52, "Breakdown · strings", { strings: STR_B }],
    [60, 0.52, "Breakdown · wah", { wah: WAH_B }],
    [64, 0.52, "Breakdown · everyone back", { drums: DRUMS_A, bass: BASS_A, strings: STR_A, wah: WAH_A, clav: CLAV_A, shimmer: SHIM_A }],
    [72, 0.52, "Crescendo · every part hotter", { drums: DRUMS_C1, bass: BASS_C1, strings: STR_C1 }],
    [80, 0.52, "Crescendo · eighth-note bass, busier clav and wah", { bass: BASS_C2, clav: CLAV_C2, wah: WAH_C2, shimmer: SHIM_C2 }],
    [88, 0.52, "Crescendo · the riser", { drums: DRUMS_C3, bass: BASS_C3, strings: STR_C3, riser: RISER }],
    [96, 0.52, "Decrescendo · riser and clav out", { riser: null, clav: null, wah: WAH_D1 }],
    [100, 0.52, "Decrescendo · kick and clap", { drums: DRUMS_D2, wah: null }],
    [104, 0.52, "Decrescendo · bass on the ones", { shimmer: null, bass: BASS_D3, strings: STR_D3 }],
    [108, 0.52, "Decrescendo · half-time kick", { bass: null, drums: DRUMS_D4 }],
    [112, 0.52, "Decrescendo · the last chord", { drums: null, strings: STR_D5 }],
    [116, 0.52, "Finale", { strings: null, drums: FINALE_HIT, finale: FINALE_CHORD }],
    [119, 0.52, "Finale · ring out", { hush: true }],
  ];
  const BARS = [];
  {
    let active = {}, cps = STEPS[0][1], label = "";
    for (let bar = 0, s = 0; bar < LOOP; bar++) {
      let change = null;
      while (s < STEPS.length && STEPS[s][0] === bar) {
        const [, c, l, ch] = STEPS[s++];
        if (ch.hush) active = {};
        for (const k in ch) if (k !== "hush") { if (ch[k]) active[k] = ch[k]; else delete active[k]; }
        if (c !== cps) change = c;
        cps = c; label = l;
      }
      BARS.push({ parts: { ...active }, cps, change, label });
    }
  }
  const CHORDS = ["Cm7", "Fm7", "Abmaj7", "Gm7"];

  Sim.register({
    id: "disco",
    title: "Disco",
    genre: "Disco (live-coded)",
    situations: ["party", "celebrate"],
    energy: 0.8,
    about: "Gene's Disco from his live-coding set, rebuilt from its Strudel code: a 909 four-on-the-floor with a 707 cowbell, an octave-pumping saw bass on Cm Fm Ab G, detuned saw strings, a resonant wah, a funk clav and a triangle shimmer; then a breakdown to the bare kick that builds back, a crescendo with a riser, a decrescendo to one swelling chord, and a finale hit that rings out.",
    bpm: 0.52 * 240, beatsPerBar: 4, swing: 0.5, cycleBars: 1, gainDb: 0,

    instruments(ctx) {
      const raw = Tone.getContext().rawContext;
      const sr = Number(raw.sampleRate) || 44100;
      const TRIM = 0.19; // the piece's level against the rest of the playlist (Strudel has no master stage)
      const bus = raw.createGain();
      bus.gain.value = TRIM;
      bus.connect(ctx.out.input);

      // a seeded noise source, so renders are repeatable
      const rand = (seed) => () => { seed = (seed + 0x6d2b79f5) >>> 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296 * 2 - 1; };
      // RBJ biquad, linear Q, for the synthesised drums and the reverb's tone
      const biquad = (type, f, Q) => {
        let b0, b1, b2, a1, a2, x1 = 0, x2 = 0, y1 = 0, y2 = 0;
        const set = (freq) => {
          const w = 2 * Math.PI * Math.min(freq, sr * 0.49) / sr, c = Math.cos(w), al = Math.sin(w) / (2 * Q), n = 1 + al;
          if (type === "lowpass") { b0 = (1 - c) / 2 / n; b1 = (1 - c) / n; b2 = b0; }
          else if (type === "highpass") { b0 = (1 + c) / 2 / n; b1 = -(1 + c) / n; b2 = b0; }
          else { b0 = al / n; b1 = 0; b2 = -al / n; } // bandpass, 0 dB peak
          a1 = -2 * c / n; a2 = (1 - al) / n;
        };
        set(f);
        const fn = (x) => { const y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2; x2 = x1; x1 = x; y2 = y1; y1 = y; return y; };
        fn.set = set;
        return fn;
      };
      const toBuffer = (chans) => {
        const len = Math.max(1, chans[0].length), buf = raw.createBuffer(chans.length, len, sr);
        chans.forEach((d, c) => buf.copyToChannel(d, c));
        return { buf, seconds: len / sr };
      };
      const finish = (a, peak) => {
        const fade = Math.min(a.length, Math.round(0.01 * sr));
        for (let i = 0; i < fade; i++) a[a.length - 1 - i] *= i / fade;
        let m = 0; for (let i = 0; i < a.length; i++) m = Math.max(m, Math.abs(a[i]));
        if (m > 0) for (let i = 0; i < a.length; i++) a[i] *= peak / m;
        return toBuffer([a]);
      };
      const len = (s) => new Float32Array(Math.round(s * sr));

      // ---------- the drum machine (909 kick, clap, hats, ride; 707 cowbell) ----------
      const noise = rand(909);
      const kick = (() => {
        const a = len(0.75), click = biquad("highpass", 1800, 0.7); let ph = 0;
        for (let i = 0; i < a.length; i++) {
          const t = i / sr, f = 47 + 185 * Math.exp(-t / 0.021) + 28 * Math.exp(-t / 0.1);
          ph += 2 * Math.PI * f / sr;
          const body = Math.tanh(1.9 * Math.sin(ph)) / Math.tanh(1.9) * Math.min(1, t / 0.0006) * Math.exp(-t / 0.25);
          a[i] = body + click(noise()) * Math.exp(-t / 0.0016) * 0.55;
        }
        return finish(a, 0.95);
      })();
      const clap = (() => {
        const a = len(0.45), bp = biquad("bandpass", 1150, 1.6), air = biquad("bandpass", 2600, 1.1), hp = biquad("highpass", 450, 0.7);
        for (let i = 0; i < a.length; i++) {
          const t = i / sr; let e = 0;
          for (const o of [0, 0.0105, 0.021]) if (t >= o) e += Math.exp(-(t - o) / 0.0032);
          if (t >= 0.031) e += 1.1 * Math.exp(-(t - 0.031) / 0.07);
          const n = noise();
          a[i] = hp(bp(n) * e + air(n) * (t >= 0.031 ? 0.35 * Math.exp(-(t - 0.031) / 0.11) : 0.2 * e));
        }
        return finish(a, 0.9);
      })();
      const metal = (freqs) => { const ph = freqs.map(() => 0); return () => {
        let s = 0; for (let k = 0; k < freqs.length; k++) { ph[k] = (ph[k] + freqs[k] / sr) % 1; s += ph[k] < 0.5 ? 1 : -1; }
        return s / freqs.length; }; };
      const hat = (seconds, decay, peak) => {
        const a = len(seconds), m = metal([263, 400, 421, 474, 587, 845].map((f) => f * 1.47)), bp = biquad("bandpass", 10000, 0.9),
          hp = biquad("highpass", 7000, 0.7), hp2 = biquad("highpass", 7000, 0.7);
        for (let i = 0; i < a.length; i++) {
          const t = i / sr, e = Math.min(1, t / 0.0005) * Math.exp(-t / decay);
          a[i] = hp2(hp(bp(0.55 * m() + 0.6 * noise()))) * e;
        }
        return finish(a, peak);
      };
      const hh = hat(0.14, 0.022, 0.9), oh = hat(0.7, 0.19, 0.9);
      const ride = (() => {
        const a = len(2), m = metal([340, 465, 560, 720, 850, 1250].map((f) => f * 2.3)), bp = biquad("bandpass", 7500, 0.7), hp = biquad("highpass", 3500, 0.7);
        for (let i = 0; i < a.length; i++) {
          const t = i / sr, e = 0.4 * Math.exp(-t / 0.012) + 0.6 * Math.exp(-t / 0.6);
          a[i] = hp(bp(0.7 * m() + 0.35 * noise())) * e;
        }
        return finish(a, 0.85);
      })();
      const cowbell = (() => {
        const a = len(0.4), bp = biquad("bandpass", 1000, 1.2);
        const sq = (f, t) => { let s = 0; for (let k = 1; k * f < sr * 0.45; k += 2) s += Math.sin(2 * Math.PI * k * f * t) / k; return s; };
        for (let i = 0; i < a.length; i++) {
          const t = i / sr, e = Math.min(1, t / 0.0008) * (0.7 * Math.exp(-t / 0.018) + 0.3 * Math.exp(-t / 0.11)), x = sq(570, t) + sq(850, t);
          a[i] = (bp(x) * 0.8 + x * 0.15) * e;
        }
        return finish(a, 0.9);
      })();
      const KIT = { bd: kick, cp: clap, hh, oh, ride, cb: cowbell };

      // ---------- superdough's chain ----------
      // getParamADSR, linear
      const paramADSR = (param, attack, decay, sustain, release, begin, end) => {
        const peak = 1, sustainVal = sustain, duration = end - begin;
        const at = (time) => (attack > time ? time * (attack ? peak / attack : 0) : (time - attack) * (decay ? (sustainVal - peak) / decay : 0) + peak);
        param.setValueAtTime(0, begin);
        if (attack > duration) param.linearRampToValueAtTime(at(duration), end);
        else if (attack + decay > duration) {
          param.linearRampToValueAtTime(at(attack), begin + attack);
          param.linearRampToValueAtTime(at(duration), end);
        } else {
          param.linearRampToValueAtTime(at(attack), begin + attack);
          param.linearRampToValueAtTime(at(attack + decay), begin + attack + decay);
          param.setValueAtTime(sustainVal, end);
        }
        param.linearRampToValueAtTime(0, end + release);
      };
      // getADSRValues
      const adsr = (p, defaults) => {
        const { attack: a, decay: d, sustain: s, release: r } = p;
        if (a == null && d == null && s == null && r == null) return defaults;
        const sus = s != null ? s : (a != null && d == null) || (a == null && d == null) ? 1 : 0.001;
        return [Math.max(a ?? 0, 0.001), Math.max(d ?? 0, 0.001), Math.min(sus, 1), Math.max(r ?? 0, 0.01)];
      };
      const curves = {};
      const shapeCurve = (amount) => {
        if (curves[amount]) return curves[amount];
        const s1 = amount < 1 ? amount : 1 - 4e-10, k = (2 * s1) / (1 - s1), n = 4096, c = new Float32Array(n);
        for (let i = 0; i < n; i++) { const x = (i / (n - 1)) * 2 - 1; c[i] = ((1 + k) * x) / (1 + k * Math.abs(x)); }
        return (curves[amount] = c);
      };
      // one feedback delay per orbit
      const delays = {};
      const delayFor = (orbit, time, fb, t) => {
        let d = delays[orbit];
        if (!d) {
          const node = raw.createDelay(1), loop = raw.createGain();
          node.delayTime.value = time; loop.gain.value = fb;
          node.connect(loop); loop.connect(node); node.connect(bus);
          d = delays[orbit] = { node, loop };
        }
        d.node.delayTime.setValueAtTime(time, t);
        d.loop.gain.setValueAtTime(Math.min(Math.max(fb, 0), 0.98), t);
        return d.node;
      };
      // one reverb per orbit and size (Strudel regenerates an orbit's impulse when its size changes)
      const reverbs = {};
      const reverbFor = (orbit, size) => {
        const key = `${orbit}:${size}`;
        if (reverbs[key]) return reverbs[key];
        const total = Math.round(size * 1.5 * sr), decayBase = Math.pow(1 / 1000, 1 / Math.round(size * sr)), fadeIn = Math.round(0.1 * sr);
        const chans = [0, 1].map((c) => {
          const r = rand(1000 * size + 10 * orbit + c), d = new Float32Array(Math.max(1, total)), lp = biquad("lowpass", 15000, 1);
          let g = 1;
          for (let j = 0; j < d.length; j++) {
            if (j % 64 === 0) lp.set(15000 + (1000 - 15000) * Math.min(1, j / sr / size));
            d[j] = lp(r() * g * (j < fadeIn ? j / fadeIn : 1));
            g *= decayBase;
          }
          return d;
        });
        const conv = raw.createConvolver();
        conv.buffer = toBuffer(chans).buf;
        conv.connect(bus);
        return (reverbs[key] = conv);
      };

      const play = (time, ev, durSec) => {
        const p = ev.p, nodes = [];
        let src, stopAt;
        if (p.s) { // a sample: played whole, superdough's sample envelope
          const smp = KIT[p.s], bs = raw.createBufferSource(), env = raw.createGain();
          bs.buffer = smp.buf; bs.connect(env); nodes.push(bs, env);
          paramADSR(env.gain, 0.001, 0.001, 1, 0.01, time, time + smp.seconds);
          bs.start(time); stopAt = time + smp.seconds + 0.02; bs.stop(stopAt);
          src = env;
        } else { // an oscillator, x0.3, the synth envelope
          const [a, d, s, r] = adsr(p, [0.001, 0.05, 0.6, 0.01]);
          const o = raw.createOscillator(), g = raw.createGain(), env = raw.createGain();
          o.type = p.wave; o.frequency.value = 440 * Math.pow(2, (ev.note - 69) / 12);
          g.gain.value = 0.3; env.gain.value = 0;
          o.connect(g); g.connect(env); nodes.push(o, g, env);
          paramADSR(env.gain, a, d, s, r, time, time + durSec);
          stopAt = time + durSec + r + 0.01;
          o.start(time); o.stop(stopAt);
          src = env;
        }
        const chain = (node) => { src.connect(node); nodes.push(node); src = node; };
        const gain = raw.createGain(); gain.gain.value = p.gain ?? 0.8; chain(gain);
        if (p.cutoff !== undefined) {
          const f = raw.createBiquadFilter(); f.type = "lowpass"; f.frequency.value = p.cutoff; f.Q.value = p.resonance ?? 1; chain(f);
        }
        if (p.shape !== undefined) { const w = raw.createWaveShaper(); w.curve = shapeCurve(p.shape); chain(w); }
        if (p.pan !== undefined) { const pn = raw.createStereoPanner(); pn.pan.value = 2 * p.pan - 1; chain(pn); }
        src.connect(bus);
        const orbit = p.orbit ?? 1;
        if (p.delay > 0) { const s = raw.createGain(); s.gain.value = p.delay; src.connect(s); s.connect(delayFor(orbit, p.delaytime ?? 0.25, p.delayfeedback ?? 0.5, time)); nodes.push(s); }
        if (p.room > 0) { const s = raw.createGain(); s.gain.value = p.room; src.connect(s); s.connect(reverbFor(orbit, p.roomsize ?? 2)); nodes.push(s); }
        nodes[0].onended = () => nodes.forEach((n) => { try { n.disconnect(); } catch (e) { /* gone */ } });
      };
      const track = (layer) => ({ layer, humanize: { timing: 0, vel: 0 }, play });
      return {
        drums: track("drums"), bass: track("bass"), strings: track("harmony"), wah: track("harmony"),
        clav: track("melody"), shimmer: track("texture"), riser: track("melody"), finale: track("harmony"),
      };
    },

    compose({ cycle }) {
      const bar = cycle % LOOP, a = bar + OFFSET, b = BARS[bar];
      const events = [];
      for (const name in b.parts) {
        for (const e of b.parts[name](a)) {
          events.push({ track: name, bar: 0, beat: e.pos * 4, dur: Math.max(e.dur * 4, 0.05), note: e.note, vel: 1, p: e.p, straight: true });
        }
      }
      const res = { events, harmony: [{ bar: 0, beat: 0, dur: 4, chord: bar >= 112 ? "Cm7" : CHORDS[a % 4] }], section: b.label };
      if (b.change) res.tempo = { bpm: b.change * 240 };
      return res;
    },
  });
})();
