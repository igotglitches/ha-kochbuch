//! REST API for the shopping list (#15): combined ingredients of the pinned recipes.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::routing::post;
use serde::Deserialize;
use serde_json::json;

use super::{ApiError, ApiResult, Shared, json_ok, parse_body};
use crate::cooklang;
use crate::py;
use crate::scaling::format_number;
use crate::shopping::{RecipeList, combine, recipe_ingredients};

pub fn routes() -> Router<Shared> {
    Router::new().route("/api/shopping/preview", post(preview))
}

#[derive(Deserialize)]
struct RecipeChoice {
    slug: String,
    servings: Option<f64>,
}

#[derive(Deserialize)]
struct PreviewIn {
    recipes: Vec<RecipeChoice>,
}

async fn preview(State(state): State<Shared>, body: Bytes) -> ApiResult {
    let body: PreviewIn = parse_body(&body)?;
    let mut recipes = Vec::new();
    let mut lists = Vec::new();
    for choice in body.recipes {
        if let Some(s) = choice.servings
            && !(s > 0.0 && s <= 1000.0)
        {
            return Err(ApiError::unprocessable("servings: muss größer als 0 und höchstens 1000 sein"));
        }
        let Ok(source) = state.store.read(&choice.slug) else {
            continue; // deleted meanwhile: just leave it out
        };
        let unreadable = || {
            ApiError::unprocessable(format!(
                "Das Rezept „{}“ hat einen Fehler und kann nicht gelesen werden.",
                choice.slug
            ))
        };
        let (scaling, ingredients) = recipe_ingredients(&source, choice.servings).map_err(|_| unreadable())?;
        let meta = cooklang::parse(&source).map_err(|_| unreadable())?.metadata;
        let title = py::or(meta.get("title")).map_or(choice.slug.clone(), py::py_str);
        recipes.push(json!({
            "slug": choice.slug, "title": title,
            "servings": scaling.servings, "base_servings": scaling.base_servings,
            "servings_label": scaling.servings.filter(|s| *s != 0.0).map_or(String::new(), |s| format_number(s, "Stück")),
        }));
        lists.push(RecipeList { title, ingredients });
    }
    Ok(json_ok(json!({"recipes": recipes, "items": combine(&lists)})))
}
