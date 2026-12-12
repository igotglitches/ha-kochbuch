"""REST API for the shopping list (#15): combined ingredients of the pinned recipes."""

from __future__ import annotations

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel, Field

from . import cooklang
from .scaling import format_number
from .shopping import combine, recipe_ingredients
from .store import NotFound, RecipeStore

class RecipeChoice(BaseModel):
    slug: str
    servings: float | None = Field(default=None, gt=0, le=1000)


class PreviewIn(BaseModel):
    recipes: list[RecipeChoice]


def build_shopping_router(store: RecipeStore) -> APIRouter:
    r = APIRouter(prefix="/api/shopping")

    @r.post("/preview")
    def preview(body: PreviewIn) -> dict:
        recipes, lists = [], []
        for choice in body.recipes:
            try:
                source = store.read(choice.slug)
                scaling, ingredients = recipe_ingredients(source, choice.servings)
            except NotFound:
                continue  # deleted meanwhile: just leave it out
            except cooklang.CooklangError:
                raise HTTPException(422, f"Das Rezept „{choice.slug}“ hat einen Fehler und kann nicht gelesen werden.")
            title = str(cooklang.parse(source)["metadata"].get("title") or choice.slug)
            recipes.append({
                "slug": choice.slug, "title": title,
                "servings": scaling["servings"], "base_servings": scaling["base_servings"],
                "servings_label": format_number(scaling["servings"], "Stück") if scaling["servings"] else "",
            })
            lists.append({"title": title, "ingredients": ingredients})
        return {"recipes": recipes, "items": combine(lists)}

    return r
