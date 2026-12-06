import pytest

from app import cooklang
from app.cooklang import compose, make_ingredient_token, parse, parse_amount, parse_quantity, parse_step, split_blocks


def ing(items):
    return [i for i in items if i["type"] == "ingredient"]


@pytest.mark.parametrize("text,expected", [
    ("2", (2, None)), ("1,5", (1.5, None)), ("1.5", (1.5, None)), ("1/2", (0.5, None)),
    ("1 1/2", (1.5, None)), ("½", (0.5, None)), ("1½", (1.5, None)), ("2-3", (2, 3)),
    ("2 – 3", (2, 3)), ("etwas", (None, None)), ("", (None, None)), ("1/0", (None, None)),
])
def test_parse_amount(text, expected):
    assert parse_amount(text) == expected


def test_parse_quantity_variants():
    assert parse_quantity("200%g") | {} == {"amount": 200, "amount_max": None, "amount_text": "200", "unit": "g", "fixed": False}
    assert parse_quantity("=1%Prise")["fixed"] is True
    assert parse_quantity("200 g")["unit"] == "g"
    assert parse_quantity("1 1/2 cups")["amount"] == 1.5
    assert parse_quantity("1 1/2 cups")["unit"] == "cups"
    assert parse_quantity("eine Handvoll")["amount"] is None
    assert parse_quantity("eine Handvoll")["amount_text"] == "eine Handvoll"


def test_single_and_multi_word_ingredients():
    items = parse_step("Mix @flour and stir in @brown sugar{100%g} with @salt.")
    names = [i["name"] for i in ing(items)]
    assert names == ["flour", "brown sugar", "salt"]
    assert ing(items)[1]["amount"] == 100
    # punctuation after a single-word ingredient stays text
    assert items[-1] == {"type": "text", "value": "."}


def test_umlauts_note_and_modifiers():
    items = parse_step("@Zwiebel{1}(gewürfelt) und @?Muskatnuss{1%Prise} und @-Wasser{}")
    z, m, w = ing(items)
    assert z["name"] == "Zwiebel" and z["note"] == "gewürfelt"
    assert m["optional"] is True
    assert w["hidden"] is True


def test_cookware_and_timers():
    items = parse_step("In der #Pfanne ~{5%Minuten} braten, dann im #großen Topf{} ~ruhen{1%h} lassen.")
    kinds = [(i["type"], i.get("name")) for i in items if i["type"] != "text"]
    assert kinds == [("cookware", "Pfanne"), ("timer", ""), ("cookware", "großen Topf"), ("timer", "ruhen")]
    timer = [i for i in items if i["type"] == "timer"][1]
    assert timer["amount"] == 1 and timer["unit"] == "h"


def test_email_and_tilde_text_are_not_tokens():
    items = parse_step("Frag info@example.com, ca. ~5 Minuten")
    assert all(i["type"] == "text" for i in items)


def test_offsets_point_into_raw_text():
    text = "Erst @Mehl{200%g} -- Kommentar @Zucker{1}\nund dann @Eier{2} dazu."
    items = parse_step(text)
    for i in ing(items):
        assert text[i["start"]:i["end"]].startswith("@" + i["name"])
    assert [i["name"] for i in ing(items)] == ["Mehl", "Eier"]  # commented token ignored


def test_block_comment_removed():
    items = parse_step("A [- @geheim{1} -] B")
    assert ing(items) == []
    assert items == [{"type": "text", "value": "A B"}]


def test_newlines_in_step_become_spaces():
    items = parse_step("Zeile eins\nZeile zwei")
    assert items == [{"type": "text", "value": "Zeile eins Zeile zwei"}]


SAMPLE = """---
title: Test
tags: [a, b]
servings: 4
---

= Teig

Mische @Mehl{200%g} und @Milch{250%ml}.
Gut rühren.

> Ein Tipp
> über zwei Zeilen

Backe ~{20%min}.
"""


def test_parse_document():
    doc = parse(SAMPLE)
    assert doc["metadata"]["title"] == "Test"
    types = [b["type"] for b in doc["blocks"]]
    assert types == ["section", "step", "note", "step"]
    assert doc["blocks"][1]["section"] == "Teig"
    assert doc["blocks"][1]["number"] == 1 and doc["blocks"][3]["number"] == 2
    assert doc["blocks"][2]["text"] == "Ein Tipp\nüber zwei Zeilen"


def test_section_directly_followed_by_step_and_legacy_metadata():
    meta, blocks = split_blocks(">> servings: 2\n>> title: Alt\n== Soße ==\nRühren.\n")
    assert meta == {"servings": 2, "title": "Alt"}
    assert blocks == [{"type": "section", "text": "Soße"}, {"type": "step", "text": "Rühren."}]


def test_invalid_front_matter_raises_german_error():
    with pytest.raises(cooklang.CooklangError, match="YAML"):
        parse("---\ntitle: [kaputt\n---\nText")


def test_compose_roundtrip():
    meta, blocks = split_blocks(SAMPLE)
    again = compose(meta, blocks)
    assert split_blocks(again) == (meta, blocks)
    assert again.startswith("---\ntitle: Test\ntags:\n- a\n- b\nservings: 4\n---\n")


def test_compose_orders_metadata_and_drops_empty():
    src = compose({"source": "x", "title": "T", "status": "gesammelt", "form": ""}, [{"type": "step", "text": " A "}])
    assert src == "---\ntitle: T\nstatus: gesammelt\nsource: x\n---\n\nA\n"


def test_crlf_and_bom():
    doc = parse("﻿---\r\ntitle: X\r\n---\r\n\r\nSchritt @Salz.\r\n")
    assert doc["metadata"]["title"] == "X"
    assert ing(doc["blocks"][0]["items"])[0]["name"] == "Salz"


def test_make_ingredient_token():
    assert make_ingredient_token("Mehl", "200", "g") == "@Mehl{200%g}"
    assert make_ingredient_token("braune Butter", note="kalt") == "@braune Butter{}(kalt)"
    assert make_ingredient_token("Salz", "1", "Prise", fixed=True, optional=True) == "@?Salz{=1%Prise}"
    token = make_ingredient_token("Me{h}l@", "2")
    assert parse_step(token)[0]["name"] == "Mehl"
