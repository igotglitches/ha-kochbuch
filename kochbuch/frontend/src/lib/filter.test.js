import { describe, expect, it } from 'vitest';
import { ANY_TIME, DISLIKED, closestRecipes, cycleTag, tagState, ingredientHits, ingredientMatches, parseIngredients, OTHER_GROUP, TIME_STEPS, allTags, groupTags, filterRecipes, fold, formatMinutes, formatServings, loadFilter, timeStepLabel, toggle } from './filter.js';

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
    expect(loadFilter('{"q":"x","statuses":["bewährt"],"tags":["süß"],"timeStep":1}')).toEqual({ q: 'x', statuses: ['bewährt'], tags: ['süß'], timeStep: 1, have: '', haveMode: 'any', excluded: [] });
    expect(loadFilter('{"q":"x","status":"bewährt","tag":"süß"}')).toEqual({ q: 'x', statuses: [], tags: [], timeStep: ANY_TIME, have: '', haveMode: 'any', excluded: [] });
    expect(loadFilter('{"timeStep":99}').timeStep).toBe(ANY_TIME);
    expect(loadFilter('kaputt')).toEqual({ q: '', statuses: [], tags: [], timeStep: ANY_TIME, have: '', haveMode: 'any', excluded: [DISLIKED] });
    expect(loadFilter(null)).toEqual({ q: '', statuses: [], tags: [], timeStep: ANY_TIME, have: '', haveMode: 'any', excluded: [DISLIKED] });
  });
  it('formats minutes', () => {
    expect(formatMinutes(45)).toBe('45 Min.');
    expect(formatMinutes(75)).toBe('1 Std. 15 Min.');
    expect(formatMinutes(null)).toBe('');
  });
  it('formats servings', () => expect(formatServings(4.5)).toBe('4,5'));
});

describe('ingredient search (what do I have)', () => {
  const H = [
    { title: 'Chili', status: 'gesammelt', tags: [], ingredients: ['Rinderhackfleisch', 'Zwiebel', 'Kidneybohnen', 'Paprika'] },
    { title: 'Bolognese', status: 'gesammelt', tags: [], ingredients: ['Hackfleisch', 'rote Zwiebeln', 'Tomaten'] },
    { title: 'Reispfanne', status: 'gesammelt', tags: [], ingredients: ['Basmatireis', 'Paprika', 'Eier'] },
    { title: 'Milchreis', status: 'gesammelt', tags: [], ingredients: ['Milch', 'Milchreis', 'Zucker'] },
  ];
  const titles = (opts) => filterRecipes(H, opts).map((r) => r.title);

  it('splits the input on commas, semicolons and lines', () => {
    expect(parseIngredients(' Hackfleisch, Zwiebeln;Paprika\n, ')).toEqual(['Hackfleisch', 'Zwiebeln', 'Paprika']);
  });

  it('matches plurals, compounds and umlauts', () => {
    expect(ingredientMatches('Zwiebeln', 'Zwiebel')).toBe(true);
    expect(ingredientMatches('Zwiebel', 'rote Zwiebeln')).toBe(true);
    expect(ingredientMatches('Hackfleisch', 'Rinderhackfleisch')).toBe(true);
    expect(ingredientMatches('Tomate', 'Tomaten')).toBe(true);
    expect(ingredientMatches('Reis', 'Basmatireis')).toBe(true);
    expect(ingredientMatches('Ei', 'Eier')).toBe(true);
    expect(ingredientMatches('Ei', 'Basmatireis')).toBe(false);
    expect(ingredientMatches('Oel', 'Olivenöl')).toBe(true);
  });

  it('"any": at least one, recipes with most hits first', () => {
    expect(titles({ have: ['Hackfleisch', 'Zwiebeln', 'Paprika'] })).toEqual(['Chili', 'Bolognese', 'Reispfanne']);
    expect(ingredientHits(H[0], ['Hackfleisch', 'Zwiebeln', 'Paprika'])).toBe(3);
  });

  it('"all": every entered ingredient must be in the recipe (others may be needed too)', () => {
    expect(titles({ have: ['Hackfleisch', 'Zwiebeln'], haveMode: 'all' })).toEqual(['Bolognese', 'Chili']);
    expect(titles({ have: ['Hackfleisch', 'Zwiebeln', 'Paprika'], haveMode: 'all' })).toEqual(['Chili']);
  });

  it('nothing entered: no restriction', () => {
    expect(titles({ have: [], haveMode: 'all' })).toHaveLength(4);
  });

  it('restores the saved search', () => {
    expect(loadFilter('{"have":"Ei","haveMode":"all"}')).toMatchObject({ have: 'Ei', haveMode: 'all' });
    expect(loadFilter('{"haveMode":"x"}')).toMatchObject({ have: '', haveMode: 'any' });
  });
});

describe('excluding tags (second click)', () => {
  it('cycles off -> included -> excluded -> off', () => {
    let s = { tags: [], excluded: [] };
    s = cycleTag(s, 'Ofen');
    expect(s).toEqual({ tags: ['Ofen'], excluded: [] });
    expect(tagState('Ofen', s.tags, s.excluded)).toBe('in');
    s = cycleTag(s, 'Ofen');
    expect(s).toEqual({ tags: [], excluded: ['Ofen'] });
    expect(tagState('Ofen', s.tags, s.excluded)).toBe('out');
    s = cycleTag(s, 'Ofen');
    expect(s).toEqual({ tags: [], excluded: [] });
    expect(tagState('Ofen', s.tags, s.excluded)).toBe('off');
  });

  it('hides recipes with an excluded tag', () => {
    expect(filterRecipes(R, { excluded: ['süß'] }).map((r) => r.title)).toEqual(['Kartoffelsuppe']);
    expect(filterRecipes(R, { excluded: ['süß', 'suppe'] })).toEqual([]);
  });

  it('combines with included tags', () => {
    const groups = [{ name: 'Art', tags: ['backen', 'suppe'] }];
    expect(filterRecipes(R, { tags: ['süß'], excluded: ['backen'], tagGroups: groups }).map((r) => r.title))
      .toEqual(['Pfannkuchen']);
  });

  it('restores excluded tags, never a tag that is also included', () => {
    expect(loadFilter('{"tags":["a"],"excluded":["a","b",3]}')).toMatchObject({ tags: ['a'], excluded: ['b'] });
  });
});

describe('closest recipes when nothing matches (#13)', () => {
  const C = [
    { title: 'Auflauf', status: 'gesammelt', tags: ['ofen', 'vegetarisch'], ingredients: ['Nudeln', 'Käse'], total_minutes: 60 },
    { title: 'Salat', status: 'bewährt', tags: ['vegetarisch'], ingredients: ['Gurke'], total_minutes: 10 },
    { title: 'Braten', status: 'bewährt', tags: ['ofen'], ingredients: ['Rind'], total_minutes: 180 },
  ];

  it('returns the recipes meeting most criteria, with what they miss', () => {
    // ofen + vegetarisch + bis 30 Min.: nobody has all three
    const opts = { tags: ['ofen', 'vegetarisch'], maxMinutes: 30 };
    expect(filterRecipes(C, opts)).toEqual([]);
    const res = closestRecipes(C, opts);
    expect(res.total).toBe(3);
    expect(res.met).toBe(2);
    expect(res.recipes.map((x) => x.recipe.title)).toEqual(['Auflauf', 'Salat']);
    expect(res.recipes[0].missing).toEqual(['bis 30 Min.']);
    expect(res.recipes[1].missing).toEqual(['ofen']);
  });

  it('tags in one group form one criterion; excluded tags count each', () => {
    const groups = [{ name: 'Art', tags: ['ofen', 'vegetarisch'] }];
    const res = closestRecipes(C, { tags: ['ofen', 'vegetarisch'], excluded: [], statuses: ['standard'], tagGroups: groups });
    expect(res.total).toBe(2);
    expect(res.recipes.map((x) => x.recipe.title)).toEqual(['Auflauf', 'Braten', 'Salat']);
    expect(res.recipes[0].missing).toEqual(['Standard']);
    const ex = closestRecipes(C, { excluded: ['ofen', 'vegetarisch'], statuses: ['bewährt'] });
    expect(ex.total).toBe(3);
    expect(ex.recipes.map((x) => x.recipe.title)).toEqual(['Braten', 'Salat']);
  });

  it('ingredient terms count one each in "all" mode', () => {
    const res = closestRecipes(C, { have: ['Nudeln', 'Gurke', 'Rind'], haveMode: 'all' });
    expect(res.total).toBe(3);
    expect(res.met).toBe(1);
    expect(res.recipes).toHaveLength(3);
    expect(res.recipes[0].missing).toEqual(['mit Gurke', 'mit Rind']);
  });

  it('a single criterion or nothing met gives no fallback; free text stays strict', () => {
    expect(closestRecipes(C, { tags: ['suppe'] }).recipes).toEqual([]);
    expect(closestRecipes(C, { tags: ['suppe'], statuses: ['standard'] }).recipes).toEqual([]);
    const res = closestRecipes(C, { q: 'salat', tags: ['ofen'], maxMinutes: 30 });
    expect(res.recipes.map((x) => x.recipe.title)).toEqual(['Salat']);
  });
});

describe('disliked recipes', () => {
  const R = [
    { title: 'Gut', status: 'bewährt', tags: [], ingredients: [], total_minutes: 90 },
    { title: 'Schlecht', status: 'bewährt', tags: [DISLIKED], ingredients: [], total_minutes: 10 },
  ];
  const excluded = [DISLIKED];

  it('are hidden and never offered as a near match', () => {
    expect(filterRecipes(R, { excluded }).map((r) => r.title)).toEqual(['Gut']);
    const near = closestRecipes(R, { excluded, statuses: ['bewährt'], maxMinutes: 30 });
    expect(near.recipes.map((s) => s.recipe.title)).toEqual(['Gut']);
  });
});
