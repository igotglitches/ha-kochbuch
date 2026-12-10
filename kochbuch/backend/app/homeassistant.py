"""Thin client for the Home Assistant Core API via the Supervisor proxy."""

from __future__ import annotations

import asyncio
from dataclasses import dataclass
from typing import Any

import httpx


class AIError(RuntimeError):
    """The AI task failed; the message is shown to the user (German)."""


# Gemini & co. answer "503 high demand" now and then; that is worth a retry.
_TRANSIENT = ("503", "UNAVAILABLE", "high demand", "overloaded", "429", "RESOURCE_EXHAUSTED", "timeout")
AI_RETRY_DELAYS = (3.0, 10.0)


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

    async def generate_data(
        self,
        task_name: str,
        instructions: str,
        structure: dict[str, Any] | None = None,
        attachments: list[dict[str, str]] | None = None,
        entity_id: str | None = None,
        retry_delays: tuple[float, ...] = AI_RETRY_DELAYS,
    ) -> dict[str, Any]:
        """Run ai_task.generate_data and return its ``data`` (dict when a structure is given)."""
        if not self._token:
            raise AIError("Die KI ist nur verfügbar, wenn das Kochbuch als Add-on in Home Assistant läuft.")
        payload: dict[str, Any] = {"task_name": task_name, "instructions": instructions}
        if structure:
            payload["structure"] = structure
        if attachments:
            payload["attachments"] = attachments
        if entity_id:
            payload["entity_id"] = entity_id
        last = ""
        for delay in (0.0, *retry_delays):
            if delay:
                await asyncio.sleep(delay)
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
            if not any(t.lower() in last.lower() for t in _TRANSIENT):
                break
        if any(t.lower() in last.lower() for t in _TRANSIENT):
            raise AIError("Die KI ist gerade überlastet. Bitte in ein paar Minuten noch einmal versuchen.")
        raise AIError(f"Die KI-Anfrage ist fehlgeschlagen: {last or 'unbekannter Fehler'}")
