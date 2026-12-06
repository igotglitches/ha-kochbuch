"""Thin client for the Home Assistant Core API via the Supervisor proxy."""

from __future__ import annotations

from dataclasses import dataclass

import httpx


@dataclass
class HAStatus:
    connected: bool
    detail: str
    ai_task_entities: list[str]


class HomeAssistant:
    def __init__(self, base_url: str, token: str | None, transport: httpx.AsyncBaseTransport | None = None):
        self._base_url = base_url.rstrip("/")
        self._token = token
        self._transport = transport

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
