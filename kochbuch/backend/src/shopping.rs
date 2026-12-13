//! Shopping list: the ingredients of several recipes, scaled and combined (#15).

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::cooklang::{self, CooklangError};
use crate::scaling::{AggInput, Aggregated, ScalingInfo, aggregate_ingredients, format_quantity, scale_recipe};

fn fold(s: &str) -> String {
    let mut s = s.trim().to_lowercase();
    for (a, b) in [("ä", "ae"), ("ö", "oe"), ("ü", "ue"), ("ß", "ss")] {
        s = s.replace(a, b);
    }
    WHITESPACE.replace_all(&s, " ").into_owned()
}

static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
// preparation words that do not change what you buy ("weiche Butter" = Butter)
static PREP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)^(?:(?:weich|kalt|warm|zimmerwarm|zerlassen|geschmolzen|flüssig|frisch|gehackt|gewürfelt|",
        r"gerieben|geschält|gekocht|klein|groß|mittelgroß|fein|grob|melted|softened|fresh|chopped)[\p{L}\p{N}_]*\s+)+",
    ))
    .unwrap()
});
static PLURAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(en|er|n|e|s)$").unwrap());

/// Name as bought: without preparation words.
pub fn shop_name(name: &str) -> String {
    let stripped = PREP.replace(name.trim(), "");
    if stripped.is_empty() { name.trim().into() } else { stripped.into_owned() }
}

/// 'Zwiebeln' and 'Zwiebel', 'Eier' and 'Ei', 'weiche Butter' and 'Butter' share a key.
pub fn name_key(name: &str) -> String {
    let folded = fold(&shop_name(name));
    let mut words: Vec<&str> = folded.split(' ').collect();
    let last_word = words.pop().unwrap_or_default();
    let last = PLURAL.replace(last_word, "");
    let last = if last.chars().count() >= 2 { last.into_owned() } else { last_word.to_string() };
    words.push(&last);
    words.join(" ")
}

// you cannot buy 0.9 packets or 3 2/3 eggs: these are rounded up on the shopping list
const WHOLE_UNITS: &[&str] = &[
    "",
    "stück",
    "stk",
    "stk.",
    "pck",
    "pck.",
    "päckchen",
    "packung",
    "packungen",
    "dose",
    "dosen",
    "bund",
    "becher",
    "glas",
    "gläser",
    "flasche",
    "flaschen",
    "beutel",
    "kopf",
    "köpfe",
    "knolle",
    "knollen",
    "stange",
    "stangen",
    "zehe",
    "zehen",
    "tüte",
    "tüten",
    "würfel",
    "egg",
    "eggs",
    "can",
    "cans",
];

fn round_up(item: &mut Aggregated) {
    let Some(amount) = item.amount else { return };
    if !WHOLE_UNITS.contains(&item.unit.trim().to_lowercase().as_str()) {
        return;
    }
    let up = |x: f64| (x - 0.05).ceil().max(1.0); // 3.02 stays 3
    item.amount = Some(up(amount));
    item.amount_max = item.amount_max.map(up);
    item.quantity = format_quantity(item.amount, item.amount_max, &item.amount_text, &item.unit);
}

/// Scaled, combined ingredient list of one recipe plus its servings info.
pub fn recipe_ingredients(
    source: &str,
    servings: Option<f64>,
) -> Result<(ScalingInfo, Vec<Aggregated>), CooklangError> {
    // units as written in the recipe: "2 cups flour" is easier to buy than "475 ml flour"
    let scaled = scale_recipe(&cooklang::parse(source)?, servings, None, false);
    Ok((scaled.scaling, scaled.ingredients))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShopItem {
    pub key: String,
    pub name: String,
    pub quantity: String,
    pub text: String,
    pub recipes: Vec<String>,
    pub optional: bool,
}

pub struct RecipeList {
    pub title: String,
    pub ingredients: Vec<Aggregated>,
}

struct Group<'a> {
    key: String,
    name: String,
    parts: Vec<&'a Aggregated>,
    recipes: Vec<String>,
    optional: bool,
}

fn starts_lower(s: &str) -> bool {
    s.chars().next().is_some_and(char::is_lowercase)
}

fn starts_upper(s: &str) -> bool {
    s.chars().next().is_some_and(char::is_uppercase)
}

/// Merge the ingredient lists of several recipes.
///
/// Same ingredient (by `name_key`) and same unit is added up; different units stay side by side
/// in one line ("200 g + 2 EL Butter"). Each line lists its recipes.
pub fn combine(recipes: &[RecipeList]) -> Vec<ShopItem> {
    let mut groups: Vec<Group> = Vec::new();
    for rec in recipes {
        for ing in &rec.ingredients {
            let key = name_key(&ing.name);
            let name = shop_name(&ing.name);
            let g = match groups.iter().position(|g| g.key == key) {
                Some(i) => &mut groups[i],
                None => {
                    groups.push(Group { key, name: name.clone(), parts: vec![], recipes: vec![], optional: true });
                    groups.last_mut().unwrap()
                }
            };
            if starts_lower(&g.name) && starts_upper(&name) {
                g.name = name; // German spelling ("Butter") wins over "butter"
            }
            g.parts.push(ing);
            if !g.recipes.contains(&rec.title) {
                g.recipes.push(rec.title.clone());
            }
            g.optional = g.optional && ing.optional;
        }
    }
    let mut out: Vec<ShopItem> = groups
        .into_iter()
        .map(|g| {
            let parts = g.parts.iter().map(|p| AggInput {
                name: g.key.clone(),
                amount: p.amount,
                amount_max: p.amount_max,
                amount_text: p.amount_text.clone(),
                unit: p.unit.clone(),
                note: String::new(),
                optional: p.optional,
            });
            let mut quantities: Vec<String> = Vec::new();
            for mut m in aggregate_ingredients(parts) {
                round_up(&mut m);
                if !m.quantity.is_empty() && !quantities.contains(&m.quantity) {
                    quantities.push(m.quantity);
                }
            }
            let quantity = quantities.join(" + ");
            ShopItem {
                text: format!("{quantity} {}", g.name).trim().to_string(),
                key: g.key,
                name: g.name,
                quantity,
                recipes: g.recipes,
                optional: g.optional,
            }
        })
        .collect();
    out.sort_by_key(|i| i.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPPE: &str = "---\ntitle: Zwiebelsuppe\nservings: 4\n---\n\nSchneide @Zwiebeln{4} und brate sie in @Butter{30%g} an.\nGieße @Brühe{1%l} an, würze mit @Salz{} und @Pfeffer{etwas}.\n";
    const KUCHEN: &str = "---\ntitle: Zwiebelkuchen\nservings: 2\n---\n\nVerknete @Mehl{250%g}, @Butter{2%EL} und @Butter{100%g}.\nBelege mit @Zwiebel{1} und @?Speck{100%g}.\nWürze mit @Salz{1%Prise}.\n";

    fn list(title: &str, source: &str, servings: Option<f64>) -> RecipeList {
        RecipeList { title: title.into(), ingredients: recipe_ingredients(source, servings).unwrap().1 }
    }

    fn manual(name: &str, amount: f64, unit: &str) -> Aggregated {
        Aggregated {
            name: name.into(),
            amount: Some(amount),
            amount_max: None,
            amount_text: String::new(),
            unit: unit.into(),
            notes: vec![],
            optional: false,
            quantity: String::new(),
        }
    }

    fn by_key(items: Vec<ShopItem>, name: &str) -> ShopItem {
        items.into_iter().find(|i| i.key == name_key(name)).unwrap()
    }

    #[test]
    fn name_key_merges_singular_and_plural() {
        assert_eq!(name_key("Zwiebeln"), name_key("Zwiebel"));
        assert_eq!(name_key("Eier"), name_key("Ei"));
        assert_eq!(name_key("Möhren"), name_key("möhre"));
        assert_eq!(name_key("rote Zwiebeln"), name_key("Rote Zwiebel"));
        assert_ne!(name_key("Mehl"), name_key("Milch"));
    }

    #[test]
    fn combine_adds_up_and_keeps_units_apart() {
        let items = combine(&[list("Zwiebelsuppe", SUPPE, None), list("Zwiebelkuchen", KUCHEN, None)]);
        let zw = by_key(items.clone(), "Zwiebel");
        assert_eq!(
            (zw.quantity.as_str(), zw.recipes.clone()),
            ("5", vec!["Zwiebelsuppe".into(), "Zwiebelkuchen".into()])
        );
        assert_eq!(by_key(items.clone(), "Butter").text, "130 g + 2 EL Butter");
        assert_eq!(by_key(items.clone(), "Brühe").text, "1 l Brühe");
        assert_eq!(by_key(items.clone(), "Salz").text, "1 Prise Salz"); // "Salz{}" (no amount) adds nothing
        assert_eq!(by_key(items.clone(), "Pfeffer").text, "etwas Pfeffer");
        assert!(by_key(items.clone(), "Speck").optional);
        assert!(!by_key(items, "Mehl").optional);
    }

    #[test]
    fn scaling_per_recipe() {
        let (scaling, ings) = recipe_ingredients(SUPPE, Some(8.0)).unwrap();
        assert_eq!(scaling.servings, Some(8.0));
        let q = |n: &str| ings.iter().find(|i| i.name == n).unwrap().quantity.clone();
        assert_eq!((q("Zwiebeln"), q("Butter"), q("Brühe")), ("8".into(), "60 g".into(), "2 l".into()));
    }

    #[test]
    fn preparation_words_do_not_split_items() {
        assert_eq!(name_key("weiche Butter"), name_key("Butter"));
        assert_eq!(name_key("zerlassene Butter"), name_key("Butter"));
        assert_eq!(name_key("melted butter"), name_key("Butter"));
        let lists = [
            RecipeList { title: "A".into(), ingredients: vec![manual("weiche Butter", 250.0, "g")] },
            RecipeList { title: "B".into(), ingredients: vec![manual("Butter", 10.0, "g")] },
        ];
        let items = combine(&lists);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "260 g Butter");
    }

    #[test]
    fn packets_and_pieces_are_rounded_up() {
        let items = combine(&[list("K", KUCHEN, Some(1.5))]); // base 2 servings -> factor 0.75
        assert_eq!(by_key(items, "Zwiebel").quantity, "1"); // 0.75 onions -> 1
        let lists = [RecipeList {
            title: "A".into(),
            ingredients: vec![
                manual("Backpulver", 0.9, "Pck."),
                manual("Eier", 11.0 / 3.0, ""),
                manual("Öl", 1.5, "EL"),
            ],
        }];
        let texts: Vec<_> = combine(&lists).into_iter().map(|i| i.text).collect();
        assert_eq!(texts, ["1 Pck. Backpulver", "4 Eier", "1 ½ EL Öl"]);
    }
}
