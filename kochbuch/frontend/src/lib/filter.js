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

/**
 * Filter recipe summaries.
 * - q: free text over title, tags and ingredients (every word must match)
 * - statuses: recipe must have ONE of them (empty = all)
 * - tags: recipe must have ALL of them (empty = all)
 */
export function filterRecipes(recipes, { q = '', statuses = [], tags = [] } = {}) {
  const words = fold(q).split(/\s+/).filter(Boolean);
  return recipes
    .filter((r) => !statuses.length || statuses.includes(r.status))
    .filter((r) => tags.every((t) => r.tags.includes(t)))
    .filter((r) => {
      if (!words.length) return true;
      const hay = fold([r.title, ...r.tags, ...(r.ingredients || [])].join(' '));
      return words.every((w) => hay.includes(w));
    })
    .sort((a, b) => a.title.localeCompare(b.title, 'de'));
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
  return {
    q: typeof raw.q === 'string' ? raw.q : '',
    statuses: list(raw.statuses),
    tags: list(raw.tags),
  };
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
