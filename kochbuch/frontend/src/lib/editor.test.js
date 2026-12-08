import { describe, expect, it } from 'vitest';
import { formToMeta, insertAt, metaToForm, moveBlock, parseTagInput, replaceSpan, timerToken } from './editor.js';

describe('metadata form mapping', () => {
  it('round-trips and keeps unknown keys', () => {
    const meta = { title: 'X', tags: ['a', 'b'], servings: 4, 'prep time': '10 min', 'cook time': '1 h', author: 'Oma' };
    const form = metaToForm(meta);
    expect(form.tags).toEqual(['a', 'b']);
    expect(form.extra).toEqual({ author: 'Oma' });
    const back = formToMeta({ ...form, tags: ['a', 'b ', '', 'c', 'a'], servings: '6' });
    expect(back.tags).toEqual(['a', 'b', 'c']);
    expect(back.servings).toBe(6);
    expect(back.author).toBe('Oma');
    expect(back.status).toBe('gesammelt');
    expect(back['prep time']).toBe('10 min');
    expect(back['cook time']).toBe('1 h');
  });
  it('migrates old time keys to the Cooklang standard keys', () => {
    const back = formToMeta(metaToForm({ title: 'X', 'active time': '20 min', 'total time': '1 h' }));
    expect(back['prep time']).toBe('20 min');
    expect(back['time required']).toBe('1 h');
    expect('active time' in back).toBe(false);
    expect('total time' in back).toBe(false);
  });
  it('accepts tags written as text in old files', () => {
    expect(metaToForm({ tags: 'x, y' }).tags).toEqual(['x', 'y']);
    expect(parseTagInput(' Sommer, , Grillen ')).toEqual(['Sommer', 'Grillen']);
  });
  it('keeps non-numeric servings as text', () => {
    expect(formToMeta(metaToForm({ servings: '12 Stücke' })).servings).toBe('12 Stücke');
  });
});

describe('text helpers', () => {
  it('inserts tokens with sensible spacing', () => {
    expect(insertAt('Gib dazu.', 3, '@Salz{}')).toEqual({ text: 'Gib @Salz{} dazu.', cursor: 11 });
    expect(insertAt('Gib', 3, '@Salz{}').text).toBe('Gib @Salz{}');
    expect(insertAt('', 0, '@Salz{}').text).toBe('@Salz{}');
    expect(insertAt('Gib ', 4, '@Salz{}').text).toBe('Gib @Salz{}');
    expect(insertAt('Gib .', 4, '@Salz{}').text).toBe('Gib @Salz{}.');
  });
  it('replaces a span', () => expect(replaceSpan('a @X{1} b', 2, 7, '@Y{2}')).toBe('a @Y{2} b'));
  it('builds timer tokens', () => {
    expect(timerToken('', '20', 'Minuten')).toBe('~{20%Minuten}');
    expect(timerToken('Ruhe{', 1, 'Stunde')).toBe('~Ruhe{1%Stunde}');
  });
  it('moves blocks within bounds', () => {
    expect(moveBlock([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
    expect(moveBlock([1, 2, 3], 0, -1)).toEqual([1, 2, 3]);
  });
});
