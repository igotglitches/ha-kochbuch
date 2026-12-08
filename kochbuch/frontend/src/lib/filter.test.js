import { describe, expect, it } from 'vitest';
import { ANY_TIME, OTHER_GROUP, TIME_STEPS, allTags, groupTags, filterRecipes, fold, formatMinutes, formatServings, loadFilter, timeStepLabel, toggle } from './filter.js';

const R = [
  { title: 'Kartoffelsuppe', status: 'ausprobiert', tags: ['suppe', 'herzhaft'], ingredients: ['Möhren', 'Sahne'], total_minutes: 55 },
  { title: 'Pfannkuchen', status: 'bewährt', tags: ['süß', 'schnell'], ingredients: ['Mehl', 'Eier'], total_minutes: 30 },
  { title: 'Apfelkuchen', status: 'standard', tags: ['süß', 'backen'], ingredients: ['Äpfel', 'Mehl'], total_minutes: null },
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
  it('filters by maximum total time, hiding recipes without time', () => {
    expect(filterRecipes(R, { maxMinutes: 30 }).map((r) => r.title)).toEqual(['Pfannkuchen']);
    expect(filterRecipes(R, { maxMinutes: 60 }).map((r) => r.title)).toEqual(['Kartoffelsuppe', 'Pfannkuchen']);
    expect(filterRecipes(R, { maxMinutes: null }).length).toBe(3);
  });
  it('tag groups: one of within a group, all across groups', () => {
    const recipes = [
      { title: 'Hähnchen Ofen', status: 'gesammelt', tags: ['Geflügel', 'Ofen'] },
      { title: 'Forelle Ofen', status: 'gesammelt', tags: ['Fisch', 'Ofen'] },
      { title: 'Fisch Pfanne', status: 'gesammelt', tags: ['Fisch'] },
      { title: 'Nudeln', status: 'gesammelt', tags: ['Nudeln', 'vegetarisch'] },
    ];
    const tagGroups = [
      { name: 'Hauptzutat', tags: ['Geflügel', 'Fisch', 'vegetarisch'] },
      { name: 'Zubereitung', tags: ['Ofen'] },
    ];
    const titles = (tags) => filterRecipes(recipes, { tags, tagGroups }).map((r) => r.title);
    expect(titles(['Geflügel', 'Fisch'])).toEqual(['Fisch Pfanne', 'Forelle Ofen', 'Hähnchen Ofen']);
    expect(titles(['Geflügel', 'Fisch', 'Ofen'])).toEqual(['Forelle Ofen', 'Hähnchen Ofen']);
    expect(titles(['Nudeln', 'Fisch'])).toEqual([]); // ungrouped tag is still required
  });
  it('groups tags, unknown ones under Weitere', () => {
    const groups = [{ name: 'Art', tags: ['Suppe', 'Eintopf'] }, { name: 'Küche', tags: ['Italienisch'] }];
    expect(groupTags(groups, ['Suppe', 'Hauptsammlung', 'Alt'])).toEqual([
      { name: 'Art', tags: ['Suppe'] },
      { name: OTHER_GROUP, tags: ['Alt', 'Hauptsammlung'] },
    ]);
    expect(groupTags(groups, [], { includeUnused: true })).toEqual(groups);
  });
  it('combines statuses and tags', () => {
    expect(filterRecipes(R, { tags: ['süß'], statuses: ['standard'] }).map((r) => r.title)).toEqual(['Apfelkuchen']);
  });
});

describe('helpers', () => {
  it('folds umlauts', () => expect(fold('Grüße Öl')).toBe('gruesse oel'));
  it('lists tags alphabetically', () => expect(allTags(R)).toEqual(['backen', 'herzhaft', 'schnell', 'suppe', 'süß']));
  it('time steps are coarse and non-linear, last = any', () => {
    expect(TIME_STEPS).toEqual([15, 30, 45, 60, 90, 120, 180, null]);
    expect([0, 3, 4, 5, ANY_TIME].map(timeStepLabel)).toEqual(['15 Min.', '1 Std.', '1 ½ Std.', '2 Std.', 'beliebig']);
  });
  it('toggles list values', () => {
    expect(toggle(['a'], 'b')).toEqual(['a', 'b']);
    expect(toggle(['a', 'b'], 'a')).toEqual(['b']);
  });
  it('loads saved filters, also old or broken ones', () => {
    expect(loadFilter('{"q":"x","statuses":["bewährt"],"tags":["süß"],"timeStep":1}')).toEqual({ q: 'x', statuses: ['bewährt'], tags: ['süß'], timeStep: 1 });
    expect(loadFilter('{"q":"x","status":"bewährt","tag":"süß"}')).toEqual({ q: 'x', statuses: [], tags: [], timeStep: ANY_TIME });
    expect(loadFilter('{"timeStep":99}').timeStep).toBe(ANY_TIME);
    expect(loadFilter('kaputt')).toEqual({ q: '', statuses: [], tags: [], timeStep: ANY_TIME });
    expect(loadFilter(null)).toEqual({ q: '', statuses: [], tags: [], timeStep: ANY_TIME });
  });
  it('formats minutes', () => {
    expect(formatMinutes(45)).toBe('45 Min.');
    expect(formatMinutes(75)).toBe('1 Std. 15 Min.');
    expect(formatMinutes(null)).toBe('');
  });
  it('formats servings', () => expect(formatServings(4.5)).toBe('4,5'));
});
