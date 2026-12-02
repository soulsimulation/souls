// #5766: a slide's words are untrusted plain text: capped, control characters dropped, first line the title.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SLIDE_LIMITS, faceShows, forgetAllText, forgetText, showText, slideOf, textHeld, wordsOf, type Slide } from './slide.ts';

test('a slide is a title and up to five short lines of plain text; nothing is a slide when empty', () => {
  assert.equal(slideOf(null), null);
  assert.equal(slideOf(42), null);
  assert.equal(slideOf(' \n\t \n'), null);
  assert.deepEqual(slideOf('Tides\n\nTwice a day\r\nThe moon pulls'), { title: 'Tides', lines: ['Twice a day', 'The moon pulls'] });
  assert.deepEqual(slideOf('Tides | Twice a day || The moon pulls'), { title: 'Tides', lines: ['Twice a day', 'The moon pulls'] });
  const many = slideOf(['Title', 'a', 'b', 'c', 'd', 'e', 'f', 'g'].join('\n'))!;
  assert.equal(many.lines.length, SLIDE_LIMITS.lines);
  const long = slideOf('x'.repeat(200))!;
  assert.equal(long.title.length, SLIDE_LIMITS.lineChars);
  assert.ok(long.title.endsWith('…'));
  assert.equal(slideOf('y\n'.repeat(1000))!.lines.length, SLIDE_LIMITS.lines, 'a huge text is cut before it is split');
});

test('markup and control characters are drawn as text or dropped, never read', () => {
  const s = slideOf('<img src=x onerror=alert(1)>\n<a href="https://example.com">link</a>‮evil\u0007​')!;
  assert.equal(s.title, '<img src=x onerror=alert(1)>', 'drawn as written: canvas text, never HTML');
  assert.deepEqual(s.lines, ['<a href="https://example.com">link</a>evil']);
});

test('a face draws its field\'s words at once, keeps them while a reference\'s words are unknown, and goes dark when cleared', () => {
  const seen: (Slide | null)[] = [];
  let disposed = 0;
  faceShows('e1', 'slide', 0, { redraw: (s) => seen.push(s), dispose: () => disposed++ });
  assert.deepEqual(seen, [null], 'dark before any words');
  showText('e1', 'slide', 'Hello\nWorld');
  assert.deepEqual(seen.at(-1), { title: 'Hello', lines: ['World'] });
  showText('e1', 'slide', null);
  assert.equal(seen.length, 2, 'words not yet read: what was shown stays');
  assert.equal(wordsOf('e1', 'slide'), 'Hello\nWorld');
  showText('e1', 'slide', 'Hello\nWorld');
  assert.equal(seen.length, 2, 'the same words draw nothing again');
  showText('e1', 'other', 'x');
  assert.equal(seen.length, 2, 'another field is not this face\'s');
  showText('e1', 'slide', undefined);
  assert.equal(seen.at(-1), null, 'cleared');
  faceShows('e1', 'slide', 0, { redraw: () => {}, dispose: () => disposed++ });
  assert.equal(disposed, 1, 'a rebuilt thing\'s face lets go of the old picture');
});

test('a thing that leaves, or a world the page leaves, takes its words and faces with it', () => {
  forgetAllText();
  let disposed = 0;
  const face = { redraw: () => {}, dispose: () => disposed++ };
  faceShows('gone', 'slide', 0, face); showText('gone', 'slide', 'Bye');
  faceShows('kept', 'slide', 0, face); showText('kept', 'slide', 'Hi');
  forgetText('gone');
  assert.equal(disposed, 1, 'the removed thing\'s face lets go of its picture');
  assert.equal(wordsOf('gone', 'slide'), null);
  assert.deepEqual(textHeld(), { words: 1, faces: 1 }, 'another thing keeps its slide');
  forgetAllText();
  assert.equal(disposed, 2);
  assert.deepEqual(textHeld(), { words: 0, faces: 0 }, 'nothing outlives the world');
});
