import { describe, expect, it } from 'vitest';
import { allTags, filterRecipes, fold, formatMinutes, formatServings } from './filter.js';

const R = [
  { title: 'Kartoffelsuppe', status: 'ausprobiert', tags: ['suppe', 'herzhaft'], ingredients: ['Möhren', 'Sahne'] },
  { title: 'Pfannkuchen', status: 'bewährt', tags: ['süß', 'schnell'], ingredients: ['Mehl', 'Eier'] },
  { title: 'Apfelkuchen', status: 'standard', tags: ['süß', 'backen'], ingredients: ['Äpfel', 'Mehl'] },
];

describe('filterRecipes', () => {
  it('sorts by title (German collation)', () => {
    expect(filterRecipes(R).map((r) => r.title)).toEqual(['Apfelkuchen', 'Kartoffelsuppe', 'Pfannkuchen']);
  });
  it('searches title, tags and ingredients, umlaut-insensitive', () => {
    expect(filterRecipes(R, { q: 'moehren' }).map((r) => r.title)).toEqual(['Kartoffelsuppe']);
    expect(filterRecipes(R, { q: 'äpfel' }).map((r) => r.title)).toEqual(['Apfelkuchen']);
    expect(filterRecipes(R, { q: 'mehl süß' }).length).toBe(2);
    expect(filterRecipes(R, { q: 'kuchen mehl' }).length).toBe(2);
  });
  it('filters by status and tag', () => {
    expect(filterRecipes(R, { status: 'bewährt' }).map((r) => r.title)).toEqual(['Pfannkuchen']);
    expect(filterRecipes(R, { tag: 'süß' }).length).toBe(2);
    expect(filterRecipes(R, { tag: 'süß', status: 'standard' }).map((r) => r.title)).toEqual(['Apfelkuchen']);
  });
});

describe('helpers', () => {
  it('folds umlauts', () => expect(fold('Grüße Öl')).toBe('gruesse oel'));
  it('orders tags by frequency', () => expect(allTags(R)).toEqual(['süß', 'backen', 'herzhaft', 'schnell', 'suppe']));
  it('formats minutes', () => {
    expect(formatMinutes(45)).toBe('45 Min.');
    expect(formatMinutes(75)).toBe('1 Std. 15 Min.');
    expect(formatMinutes(null)).toBe('');
  });
  it('formats servings', () => expect(formatServings(4.5)).toBe('4,5'));
});
