"""REST API for the shopping list (#15): preview from pinned recipes, send to a Home Assistant to-do list."""

from __future__ import annotations

from pathlib import Path

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel, Field

from . import cooklang
from .capture_api import read_settings, update_settings
from .homeassistant import HAError, HomeAssistant
from .scaling import format_number
from .shopping import combine, recipe_ingredients
from .store import NotFound, RecipeStore

DEFAULT_LISTS = ("todo.einkaufsliste", "todo.shopping_list")


class RecipeChoice(BaseModel):
    slug: str
    servings: float | None = Field(default=None, gt=0, le=1000)


class PreviewIn(BaseModel):
    recipes: list[RecipeChoice]


class SendItem(BaseModel):
    item: str = Field(min_length=1, max_length=255)
    description: str = Field(default="", max_length=500)


class SendIn(BaseModel):
    entity_id: str
    items: list[SendItem] = Field(min_length=1, max_length=200)


def build_shopping_router(store: RecipeStore, data_dir: Path, ha: HomeAssistant) -> APIRouter:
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

    @r.get("/lists")
    async def todo_lists() -> dict:
        try:
            lists = await ha.todo_lists()
        except HAError as exc:
            return {"available": False, "detail": str(exc), "lists": [], "entity": None}
        ids = [x["entity_id"] for x in lists]
        chosen = read_settings(data_dir).get("todo_entity")
        if chosen not in ids:
            chosen = next((d for d in DEFAULT_LISTS if d in ids), ids[0] if ids else None)
        return {"available": True, "detail": "", "lists": lists, "entity": chosen}

    @r.post("/send")
    async def send(body: SendIn) -> dict:
        if not body.entity_id.startswith("todo."):
            raise HTTPException(422, "Bitte eine To-do-Liste (todo.…) wählen.")
        try:
            count = await ha.add_todo_items(body.entity_id, [i.model_dump() for i in body.items])
        except HAError as exc:
            raise HTTPException(502, str(exc))
        update_settings(data_dir, todo_entity=body.entity_id)
        return {"sent": count, "entity": body.entity_id}

    return r
