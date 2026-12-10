// core/humanoid@2 on its own (lane PERF2): the viewer's look module (apps/web/src/humanoid/look.ts) needs only this def,
// and importing CORE_KIT for it put the whole core kit (~2 MB of defs) into the web bundle. core-kit.ts still lists it.
// Subpath export: `@souls/world-compiler/humanoid2`.
import type { DefInput } from '../schemas.ts';

export const HUMANOID2_DEF: DefInput = { schema: 'def/1', name: 'core-humanoid', version: 2, extends: 'core/humanoid@1', description: 'A human body on the humanoid rig whose look (frame, face, hair, clothes, hat, glasses, bag, facial hair, scarf, gloves, mask, jewellery, colours, head size, face shape, height, build, shoulders, chest, hips, weight, walking speed) is composed from the shared humanoid kit.', tags: ['body'], form: 'point', make: { kind: 'none' }, size: { box: [0.56, 1.8, 0.56] }, layer: 'solid', anchor: 'base',
    params: {
      preset: { type: 'enum', values: ['none', 'casual', 'punk', 'woman'], default: 'none' },
      frame: { type: 'enum', values: ['masc', 'fem'], default: 'masc' },
      face: { type: 'enum', values: ['open', 'pierced', 'soft', 'adventurer', 'beach', 'casual-hoodie', 'farmer', 'king', 'spacesuit', 'suit', 'swat', 'woman-adventurer', 'woman-formal', 'woman-medieval', 'woman-punk', 'woman-scifi', 'woman-soldier', 'woman-suit', 'woman-witch', 'woman-worker', 'worker'], default: 'open' },
      hair: { type: 'enum', values: ['short', 'mohawk', 'bob', 'adventurer', 'beach', 'casual-hoodie', 'king', 'suit', 'woman-adventurer', 'woman-formal', 'woman-medieval', 'woman-punk', 'woman-scifi', 'woman-soldier', 'woman-suit', 'woman-witch', 'woman-worker', 'worker', 'bald',
        // looks T3: hairstyles built from recipes (apps/web/src/humanoid/hair.ts), after `bald`; the kit's own come before it
        'crop', 'buzz', 'receding', 'side-shave', 'pixie', 'textured-top', 'slick-back', 'curly-top', 'halo', 'afro', 'cornrows', 'shaved',
        // looks T3 part B: long styles (fall, knots, locs: apps/web/src/humanoid/hair-long.ts) over part A's cap
        'shag', 'mullet', 'chin-bob', 'bob-bangs', 'wavy-bob', 'curly-shoulder', 'mid-wavy', 'long-straight', 'long-wavy', 'very-long', 'curtain', 'half-up', 'man-bun', 'top-knot', 'high-bun', 'messy-bun', 'two-buns', 'ponytail-low', 'slick-pony', 'braids-two', 'braid', 'locs', 'short-locs',
        // Gene's review: more short men's and unisex styles (recipes with locks over the cap, hair.ts)
        'spiky', 'tousled', 'quiff', 'side-part'], default: 'short' },
      hairTexture: { type: 'enum', values: ['straight', 'wavy', 'curly', 'coily'], default: 'straight' },
      top: { type: 'enum', values: ['shirt', 'jacket', 'tank', 'adventurer', 'beach', 'casual-hoodie', 'farmer', 'king', 'spacesuit', 'suit', 'swat', 'woman-adventurer', 'woman-formal', 'woman-medieval', 'woman-punk', 'woman-scifi', 'woman-soldier', 'woman-suit', 'woman-witch', 'woman-worker', 'worker'], default: 'shirt' },
      bottom: { type: 'enum', values: ['jeans', 'ripped', 'slacks', 'adventurer', 'beach', 'casual-hoodie', 'farmer', 'king', 'spacesuit', 'suit', 'swat', 'woman-adventurer', 'woman-formal', 'woman-medieval', 'woman-punk', 'woman-scifi', 'woman-soldier', 'woman-suit', 'woman-witch', 'woman-worker', 'worker'], default: 'jeans' },
      shoes: { type: 'enum', values: ['sneakers', 'boots', 'flats', 'adventurer', 'beach', 'casual-hoodie', 'farmer', 'king', 'spacesuit', 'suit', 'swat', 'woman-adventurer', 'woman-formal', 'woman-medieval', 'woman-punk', 'woman-scifi', 'woman-soldier', 'woman-suit', 'woman-witch', 'woman-worker', 'worker'], default: 'sneakers' },
      hat: { type: 'enum', values: ['none', 'cap', 'beanie', 'sunhat', 'bucket', 'bandana', 'headband', 'helmet', 'brim', 'headwrap'], default: 'none' },
      glasses: { type: 'enum', values: ['none', 'round', 'square', 'shades', 'aviator', 'bold'], default: 'none' },
      bag: { type: 'enum', values: ['none', 'backpack', 'satchel'], default: 'none' },
      pattern: { type: 'enum', values: ['plain', 'stripes', 'checks', 'knit', 'floral', 'paisley', 'tiedye', 'camo', 'dots', 'print', 'animal'], default: 'plain' },
      // looks v2 (2026-10-16): facial hair and accessories, drawn by apps/web/src/humanoid/props.ts; `accessory` colours scarf and mask
      facialHair: { type: 'enum', values: ['none', 'stubble', 'mustache', 'handlebar', 'walrus', 'goatee', 'vandyke', 'soulpatch', 'chinstrap', 'muttonchops', 'beard'], default: 'none' },
      // looks T2: a full beard's length (0 short boxed, 0.35 medium, 1 chest length) and the facial hair's own colour (follows hair1 unless set)
      beardLength: { type: 'number', min: 0, max: 1, default: 0.35 }, beard: { type: 'color', default: '#492e18' },
      scarf: { type: 'enum', values: ['none', 'scarf'], default: 'none' },
      gloves: { type: 'enum', values: ['none', 'gloves'], default: 'none' },
      mask: { type: 'enum', values: ['none', 'cloth'], default: 'none' },
      jewellery: { type: 'enum', values: ['none', 'earrings', 'necklace', 'both'], default: 'none' },
      // looks v2 body shape (proportions on the rig; the collider widens with the widest, clamped so every body fits a 0.9 m door)
      shoulders: { type: 'number', min: 0.88, max: 1.15, default: 1 }, chest: { type: 'number', min: 0.88, max: 1.2, default: 1 },
      hips: { type: 'number', min: 0.88, max: 1.2, default: 1 }, weight: { type: 'number', min: 0.8, max: 1.6, default: 1 },
      headSize: { type: 'number', min: 0.94, max: 1.08, default: 1 },
      height: { type: 'number', min: 1.5, max: 2, default: 1.75 }, build: { type: 'number', min: 0.88, max: 1.1, default: 1 }, walkSpeed: { type: 'number', min: 0.9, max: 1.4, default: 1.35 },
      skin: { type: 'color', default: '#cead86' }, hair1: { type: 'color', default: '#492e18' }, brows: { type: 'color', default: '#3e3429' }, eyes: { type: 'color', default: '#31251c' },
      top1: { type: 'color', default: '#969083' }, top2: { type: 'color', default: '#b4b4b4' }, bottom1: { type: 'color', default: '#333f47' },
      shoes1: { type: 'color', default: '#7d2734' }, soles: { type: 'color', default: '#b4b4b4' }, accent: { type: 'color', default: '#af8749' }, gear: { type: 'color', default: '#3c5a6e' },
      accessory: { type: 'color', default: '#a03a3a' },
      // looks T1 face shape: head width and length (the whole head, hair and hats with it) and jaw (narrow/pointed to broad/square)
      faceWidth: { type: 'number', min: 0.88, max: 1.12, default: 1 }, faceLength: { type: 'number', min: 0.9, max: 1.1, default: 1 }, jaw: { type: 'number', min: 0.85, max: 1.15, default: 1 },
      // looks T4: clothes cut and layered by shape (apps/web/src/humanoid/garments.ts); 'auto' and 'shoes' are the part's own
      sleeves: { type: 'enum', values: ['auto', 'long', 'elbow', 'short', 'none'], default: 'auto' },
      hem: { type: 'enum', values: ['auto', 'crop', 'regular', 'tunic'], default: 'auto' },
      legs: { type: 'enum', values: ['auto', 'long', 'knee', 'shorts'], default: 'auto' },
      feet: { type: 'enum', values: ['shoes', 'sandals', 'bare'], default: 'shoes' },
      legFit: { type: 'enum', values: ['regular', 'slim', 'wide'], default: 'regular' },
      skirt: { type: 'enum', values: ['none', 'mini', 'knee', 'midi', 'maxi'], default: 'none' },
      bottomPattern: { type: 'enum', values: ['plain', 'stripes', 'checks', 'knit', 'floral', 'paisley', 'tiedye', 'camo', 'dots', 'print', 'animal'], default: 'plain' },
      // looks T7: two-tone hair (apps/web/src/humanoid/hair-tone.ts): the second colour follows hair1 unless set
      hair2: { type: 'color', default: '#492e18' }, hairTone: { type: 'enum', values: ['solid', 'tips', 'roots', 'streaks', 'top'], default: 'solid' },
      // looks T7: an open shirt or cardigan over the top, in top2 (garments.ts)
      overshirt: { type: 'enum', values: ['none', 'open'], default: 'none' },
    } };
