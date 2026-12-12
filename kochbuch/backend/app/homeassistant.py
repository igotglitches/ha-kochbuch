"""Thin client for the Home Assistant Core API via the Supervisor proxy."""

from __future__ import annotations

import asyncio
from dataclasses import dataclass
from typing import Any, Callable

import httpx


class HAError(RuntimeError):
    """A Home Assistant call failed; the message is shown to the user (German)."""


class AIError(RuntimeError):
    """The AI task failed; the message is shown to the user (German)."""


# Gemini & co. answer "503 high demand" now and then; that is worth a retry.
_TRANSIENT = ("503", "UNAVAILABLE", "high demand", "overloaded", "429", "RESOURCE_EXHAUSTED", "timeout")
# about 3 minutes in total: Gemini's "high demand" spells often last longer than a few seconds
AI_RETRY_DELAYS = (5.0, 10.0, 20.0, 30.0, 45.0, 60.0)


@dataclass
class HAStatus:
    connected: bool
    detail: str
    ai_task_entities: list[str]


class HomeAssistant:
    def __init__(self, base_url: str, token: str | None, transport: httpx.AsyncBaseTransport | None = None,
                 retry_delays: tuple[float, ...] = AI_RETRY_DELAYS):
        self._base_url = base_url.rstrip("/")
        self._token = token
        self._transport = transport
        self.retry_delays = retry_delays

    def _client(self) -> httpx.AsyncClient:
        headers = {"Authorization": f"Bearer {self._token}"} if self._token else {}
        return httpx.AsyncClient(
            base_url=self._base_url, headers=headers, timeout=10.0, transport=self._transport
        )

    async def status(self) -> HAStatus:
        if not self._token:
            return HAStatus(False, "Kein SUPERVISOR_TOKEN (läuft nicht als Add-on)", [])
        try:
            async with self._client() as client:
                resp = await client.get("/states")
                resp.raise_for_status()
                states = resp.json()
        except httpx.HTTPError as exc:
            return HAStatus(False, f"Home Assistant nicht erreichbar: {exc}", [])
        ai = sorted(s["entity_id"] for s in states if s.get("entity_id", "").startswith("ai_task."))
        return HAStatus(True, "Verbunden", ai)

    async def generate_data(
        self,
        task_name: str,
        instructions: str,
        structure: dict[str, Any] | None = None,
        attachments: list[dict[str, str]] | None = None,
        entity_ids: list[str | None] | None = None,
        retry_delays: tuple[float, ...] | None = None,
        on_wait: Callable[[int, int, float], None] | None = None,
    ) -> dict[str, Any]:
        """Run ai_task.generate_data and return its ``data`` (dict when a structure is given).

        ``entity_ids``: tried in order in every round (None = Home Assistant's preferred entity), so a
        second AI task with another model can step in when the first one is overloaded.
        Transient errors ("503 high demand") are retried after ``retry_delays``; ``on_wait(round,
        rounds, delay)`` is called before each pause so the UI can show what is happening.
        """
        if not self._token:
            raise AIError("Die KI ist nur verfügbar, wenn das Kochbuch als Add-on in Home Assistant läuft.")
        delays = self.retry_delays if retry_delays is None else retry_delays
        targets = entity_ids or [None]
        base: dict[str, Any] = {"task_name": task_name, "instructions": instructions}
        if structure:
            base["structure"] = structure
        if attachments:
            base["attachments"] = attachments
        last = ""
        rounds = len(delays) + 1
        for n, delay in enumerate((0.0, *delays)):
            if delay:
                if on_wait:
                    on_wait(n + 1, rounds, delay)
                await asyncio.sleep(delay)
            for eid in targets:
                payload = {**base, **({"entity_id": eid} if eid else {})}
                try:
                    async with self._client() as client:
                        resp = await client.post("/services/ai_task/generate_data", params={"return_response": ""},
                                                 json=payload, timeout=180.0)
                except httpx.TimeoutException:
                    last = "timeout"
                    continue
                except httpx.HTTPError as exc:
                    raise AIError(f"Home Assistant nicht erreichbar: {exc}") from exc
                if resp.is_success:
                    data = (resp.json().get("service_response") or {}).get("data")
                    if data is None:
                        raise AIError("Die KI hat keine Antwort geliefert.")
                    return data
                last = resp.text[:500]
                if not _transient(last):
                    raise AIError(f"Die KI-Anfrage ist fehlgeschlagen: {last or 'unbekannter Fehler'}")
        raise AIError("Die KI ist gerade überlastet und hat auch nach mehreren Versuchen nicht geantwortet. "
                      "Bitte später noch einmal versuchen.")

    # -------------------------------------------------------------- to-do lists (shopping list)

    async def todo_lists(self) -> list[dict[str, str]]:
        """All to-do entities as ``{entity_id, name}``; raises HAError when HA is not reachable."""
        if not self._token:
            raise HAError("Home Assistant ist nur erreichbar, wenn das Kochbuch als Add-on läuft.")
        try:
            async with self._client() as client:
                resp = await client.get("/states")
                resp.raise_for_status()
                states = resp.json()
        except httpx.HTTPError as exc:
            raise HAError(f"Home Assistant nicht erreichbar: {exc}") from exc
        lists = [
            {"entity_id": s["entity_id"], "name": (s.get("attributes") or {}).get("friendly_name") or s["entity_id"]}
            for s in states if s.get("entity_id", "").startswith("todo.")
        ]
        return sorted(lists, key=lambda x: x["name"].lower())

    async def add_todo_items(self, entity_id: str, items: list[dict[str, str]]) -> int:
        """Add items (``{item, description}``) to a to-do list, one service call each. Returns how many."""
        if not self._token:
            raise HAError("Home Assistant ist nur erreichbar, wenn das Kochbuch als Add-on läuft.")
        done = 0
        async with self._client() as client:
            for it in items:
                payload = {"entity_id": entity_id, "item": it["item"]}
                if it.get("description"):
                    payload["description"] = it["description"]
                try:
                    resp = await client.post("/services/todo/add_item", json=payload)
                except httpx.HTTPError as exc:
                    raise HAError(f"Home Assistant nicht erreichbar ({done} von {len(items)} übertragen): {exc}") from exc
                if not resp.is_success:
                    raise HAError(f"Die Liste hat den Eintrag „{it['item']}“ abgelehnt "
                                  f"({done} von {len(items)} übertragen): {resp.text[:300]}")
                done += 1
        return done


def _transient(text: str) -> bool:
    return any(t.lower() in text.lower() for t in _TRANSIENT)
