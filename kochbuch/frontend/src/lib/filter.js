export const STATUS_LABELS = {
  gesammelt: 'Gesammelt',
  ausprobiert: 'Ausprobiert',
  bewährt: 'Bewährt',
  standard: 'Standard',
};

export function fold(s) {
  return String(s ?? '')
    .toLowerCase()
    .replace(/ä/g, 'ae').replace(/ö/g, 'oe').replace(/ü/g, 'ue').replace(/ß/g, 'ss')
    .normalize('NFKD').replace(/[̀-ͯ]/g, '');
}

// Coarse, non-linear steps for the total-time slider; null = no limit.
export const TIME_STEPS = [15, 30, 45, 60, 90, 120, 180, null];
export const ANY_TIME = TIME_STEPS.length - 1;

export function timeStepLabel(step) {
  const m = TIME_STEPS[step];
  if (m === null || m === undefined) return 'beliebig';
  if (m < 60) return `${m} Min.`;
  const h = m / 60;
  return `${h === 1.5 ? '1 ½' : h} Std.`;
}

// Short labels under the slider
export const TIME_TICKS = ['15', '30', '45', '1h', '1½h', '2h', '3h', '∞'];

export const OTHER_GROUP = 'Weitere';

/**
 * Arrange tags in the configured groups; tags in no group go to "Weitere".
 * includeUnused: also list configured tags no recipe uses yet (editor).
 */
export function groupTags(groups, presentTags, { includeUnused = false } = {}) {
  const present = new Set(presentTags);
  const grouped = new Set();
  const out = [];
  for (const g of groups || []) {
    for (const t of g.tags) grouped.add(t);
    const tags = includeUnused ? [...g.tags] : g.tags.filter((t) => present.has(t));
    if (tags.length) out.push({ name: g.name, tags });
  }
  const rest = [...present].filter((t) => !grouped.has(t)).sort((a, b) => a.localeCompare(b, 'de'));
  if (rest.length) out.push({ name: OTHER_GROUP, tags: rest });
  return out;
}

// ---------------------------------------------------- "what do I have" search

/** "Hackfleisch, Zwiebeln; Paprika" -> ["Hackfleisch", "Zwiebeln", "Paprika"] */
export function parseIngredients(text) {
  return [...new Set(String(text ?? '').split(/[,;\n]+/).map((t) => t.trim()).filter(Boolean))];
}

// crude German plural/inflection stem: Zwiebeln -> zwiebel, Tomaten -> tomat, Eier -> ei
function stem(word) {
  const s = word.replace(/(en|er|n|e|s)$/, '');
  return s.length >= 2 ? s : word;
}

/**
 * Does the user's term match an ingredient name? Longer stems match inside compounds
 * ("Hackfleisch" in "Rinderhackfleisch"), very short ones only whole words ("Ei" not in "Reis").
 */
export function ingredientMatches(term, ingredient) {
  const t = stem(fold(term).trim());
  const name = fold(ingredient);
  if (t.length >= 3) return name.includes(t);
  return name.split(/[^a-z0-9]+/).some((w) => w && stem(w) === t);
}

/** How many of the terms does the recipe contain? */
export function ingredientHits(recipe, terms) {
  const names = recipe.ingredients || [];
  return terms.filter((t) => names.some((n) => ingredientMatches(t, n))).length;
}

/**
 * Filter recipe summaries.
 * - q: free text over title, tags and ingredients (every word must match)
 * - statuses: recipe must have ONE of them (empty = all)
 * - tags: with tagGroups: in each group ONE of the selected tags, across groups ALL
 *         (faceted search); without tagGroups: ALL selected tags
 * - maxMinutes: total time at most this (recipes without time are hidden); null = any
 * - have: ingredient terms; haveMode 'any' (at least one, most hits first) or 'all' (every term)
 * - excluded: tags the recipe must NOT have ("ohne Ofen")
 */
export function filterRecipes(
  recipes,
  { q = '', statuses = [], tags = [], excluded = [], maxMinutes = null, tagGroups = null, have = [], haveMode = 'any' } = {},
) {
  const words = fold(q).split(/\s+/).filter(Boolean);
  const selected = new Set(tags);
  const inGroup = new Set((tagGroups || []).flatMap((g) => g.tags));
  const facets = [
    ...(tagGroups || []).map((g) => g.tags.filter((t) => selected.has(t))).filter((f) => f.length),
    ...tags.filter((t) => !inGroup.has(t)).map((t) => [t]), // ungrouped: each required
  ];
  return recipes
    .filter((r) => maxMinutes === null || (r.total_minutes != null && r.total_minutes <= maxMinutes))
    .filter((r) => !statuses.length || statuses.includes(r.status))
    .filter((r) => facets.every((facet) => facet.some((t) => r.tags.includes(t))))
    .filter((r) => !excluded.some((t) => r.tags.includes(t)))
    .filter((r) => {
      if (!words.length) return true;
      const hay = fold([r.title, ...r.tags, ...(r.ingredients || [])].join(' '));
      return words.every((w) => hay.includes(w));
    })
    .map((r) => ({ r, hits: have.length ? ingredientHits(r, have) : 0 }))
    .filter(({ hits }) => !have.length || (haveMode === 'all' ? hits === have.length : hits > 0))
    .sort((a, b) => b.hits - a.hits || a.r.title.localeCompare(b.r.title, 'de'))
    .map(({ r }) => r);
}

/** Restore saved filter state; tolerates older or broken formats. */
export function loadFilter(json) {
  let raw = {};
  try {
    raw = JSON.parse(json || '{}') || {};
  } catch {
    raw = {};
  }
  const list = (v) => (Array.isArray(v) ? v.filter((x) => typeof x === 'string') : []);
  const step = Number.isInteger(raw.timeStep) && raw.timeStep >= 0 && raw.timeStep <= ANY_TIME ? raw.timeStep : ANY_TIME;
  return {
    q: typeof raw.q === 'string' ? raw.q : '',
    statuses: list(raw.statuses),
    tags: list(raw.tags),
    excluded: list(raw.excluded).filter((t) => !list(raw.tags).includes(t)),
    timeStep: step,
    have: typeof raw.have === 'string' ? raw.have : '',
    haveMode: raw.haveMode === 'all' ? 'all' : 'any',
  };
}

/** Tag checkbox cycle: off -> included -> excluded -> off. Returns the new lists. */
export function cycleTag({ tags, excluded }, tag) {
  if (tags.includes(tag)) return { tags: tags.filter((t) => t !== tag), excluded: [...excluded, tag] };
  if (excluded.includes(tag)) return { tags, excluded: excluded.filter((t) => t !== tag) };
  return { tags: [...tags, tag], excluded };
}

export function tagState(tag, tags, excluded) {
  return tags.includes(tag) ? 'in' : excluded.includes(tag) ? 'out' : 'off';
}

export function toggle(list, value) {
  return list.includes(value) ? list.filter((v) => v !== value) : [...list, value];
}

/** All tags, alphabetically (a checkbox list is scanned, not ranked). */
export function allTags(recipes) {
  return [...new Set(recipes.flatMap((r) => r.tags))].sort((a, b) => a.localeCompare(b, 'de'));
}

export function formatMinutes(m) {
  if (m === null || m === undefined) return '';
  if (m < 60) return `${m} Min.`;
  const h = Math.floor(m / 60);
  const r = m % 60;
  return r ? `${h} Std. ${r} Min.` : `${h} Std.`;
}

/** Format a servings number the German way ("4", "4,5"). */
export function formatServings(n) {
  if (n === null || n === undefined) return '';
  return String(Math.round(n * 10) / 10).replace('.', ',');
}
