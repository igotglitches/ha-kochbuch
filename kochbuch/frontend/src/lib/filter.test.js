import { describe, expect, it } from 'vitest';
import { allTags, filterRecipes, fold, formatMinutes, formatServings, loadFilter, toggle } from './filter.js';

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
  it('statuses: any of them', () => {
    expect(filterRecipes(R, { statuses: ['bewährt'] }).map((r) => r.title)).toEqual(['Pfannkuchen']);
    expect(filterRecipes(R, { statuses: ['bewährt', 'standard'] }).map((r) => r.title)).toEqual(['Apfelkuchen', 'Pfannkuchen']);
  });
  it('tags: all of them', () => {
    expect(filterRecipes(R, { tags: ['süß'] }).length).toBe(2);
    expect(filterRecipes(R, { tags: ['süß', 'schnell'] }).map((r) => r.title)).toEqual(['Pfannkuchen']);
    expect(filterRecipes(R, { tags: ['süß', 'suppe'] })).toEqual([]);
  });
  it('combines statuses and tags', () => {
    expect(filterRecipes(R, { tags: ['süß'], statuses: ['standard'] }).map((r) => r.title)).toEqual(['Apfelkuchen']);
  });
});

describe('helpers', () => {
  it('folds umlauts', () => expect(fold('Grüße Öl')).toBe('gruesse oel'));
  it('lists tags alphabetically', () => expect(allTags(R)).toEqual(['backen', 'herzhaft', 'schnell', 'suppe', 'süß']));
  it('toggles list values', () => {
    expect(toggle(['a'], 'b')).toEqual(['a', 'b']);
    expect(toggle(['a', 'b'], 'a')).toEqual(['b']);
  });
  it('loads saved filters, also old or broken ones', () => {
    expect(loadFilter('{"q":"x","statuses":["bewährt"],"tags":["süß"]}')).toEqual({ q: 'x', statuses: ['bewährt'], tags: ['süß'] });
    expect(loadFilter('{"q":"x","status":"bewährt","tag":"süß"}')).toEqual({ q: 'x', statuses: [], tags: [] });
    expect(loadFilter('kaputt')).toEqual({ q: '', statuses: [], tags: [] });
    expect(loadFilter(null)).toEqual({ q: '', statuses: [], tags: [] });
  });
  it('formats minutes', () => {
    expect(formatMinutes(45)).toBe('45 Min.');
    expect(formatMinutes(75)).toBe('1 Std. 15 Min.');
    expect(formatMinutes(null)).toBe('');
  });
  it('formats servings', () => expect(formatServings(4.5)).toBe('4,5'));
});
