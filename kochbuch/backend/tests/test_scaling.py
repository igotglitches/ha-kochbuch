import math

import pytest

from app.cooklang import parse
from app.scaling import (
    aggregate_ingredients, fahrenheit_to_celsius_text, format_duration, format_number, normalize,
    parse_duration, parse_form, parse_servings, scale_recipe,
)


@pytest.mark.parametrize("x,unit,expected", [
    (250, "g", "250"), (252, "g", "250"), (37.4, "g", "37"), (7.3, "g", "7,5"),
    (1.25, "kg", "1,25"), (0.5, "EL", "½"), (1.5, "EL", "1 ½"), (2.0, "", "2"),
    (0.33, "TL", "⅓"), (0.98, "Stück", "1"), (1.4, "", "1,4"), (3.0, "Prise", "3"),
])
def test_format_number(x, unit, expected):
    assert format_number(x, unit) == expected


@pytest.mark.parametrize("amount,unit,expected", [
    (1500, "g", (1.5, "kg")), (0.25, "l", (250, "ml")), (0.5, "kg", (500, "g")),
    (5, "cl", (50, "ml")), (2, "EL", (2, "EL")), (1200, "ml", (1.2, "l")),
])
def test_normalize(amount, unit, expected):
    assert normalize(amount, unit) == pytest.approx(expected) if isinstance(expected[0], float) else normalize(amount, unit) == expected


@pytest.mark.parametrize("value,expected", [
    ("1h 30min", 90), ("90 min", 90), ("1:30", 90), ("1 Std. 15 Min.", 75), ("45", 45),
    (20, 20), ("2 Stunden", 120), ("", None), ("bald", None), ("1,5 h", 90),
])
def test_parse_duration(value, expected):
    assert parse_duration(value) == expected


def test_format_duration():
    assert format_duration(45) == "45 Min."
    assert format_duration(90) == "1 Std. 30 Min."
    assert format_duration(120) == "2 Std."
    assert format_duration(None) == ""


def test_parse_servings_and_form():
    assert parse_servings("12 Stücke") == 12
    assert parse_servings(4) == 4
    assert parse_servings("viele") is None
    round26 = parse_form("Springform rund Ø 26 cm")
    assert round26["shape"] == "rund" and round26["d"] == 26
    assert math.isclose(round26["area"], math.pi * 13 ** 2)
    rect = parse_form("eckig 20 x 30 cm")
    assert rect["shape"] == "eckig" and rect["area"] == 600
    assert parse_form("") is None


RECIPE = """---
title: T
servings: 4
form: rund 26
---

Nimm @Mehl{200%g}, @Salz{=1%Prise}, @Eier{3}, @Milch{0,5%l} und @Zucker{etwas}.

Dann noch @Mehl{50%g} und ~{10%min} warten bei 350°F.
"""


def test_scale_by_servings():
    out = scale_recipe(parse(RECIPE), servings=6)
    assert out["scaling"]["factor"] == 1.5
    assert out["scaling"]["servings"] == 6
    q = {i["name"]: i["quantity"] for i in out["ingredients"]}
    assert q == {"Mehl": "375 g", "Salz": "1 Prise", "Eier": "4 ½", "Milch": "750 ml", "Zucker": "etwas"}
    # inline step quantities are scaled too
    step = out["blocks"][0]["items"]
    assert [i["quantity"] for i in step if i["type"] == "ingredient"] == ["300 g", "1 Prise", "4 ½", "750 ml", "etwas"]


def test_scale_by_form_area():
    out = scale_recipe(parse(RECIPE), form="rund 18")
    assert out["scaling"]["factor"] == pytest.approx((18 / 26) ** 2)
    assert out["scaling"]["form"]["d"] == 18
    eggs = next(i for i in out["ingredients"] if i["name"] == "Eier")
    assert eggs["amount"] == pytest.approx(3 * (18 / 26) ** 2)


def test_form_from_round_to_rect():
    out = scale_recipe(parse(RECIPE), form="20x30")
    assert out["scaling"]["factor"] == pytest.approx(600 / (math.pi * 169))


def test_no_scaling_keeps_original_text():
    out = scale_recipe(parse(RECIPE))
    milk = next(i for i in out["blocks"][0]["items"] if i.get("name") == "Milch")
    assert milk["quantity"] == "0,5 l"
    assert out["scaling"]["factor"] == 1


def test_metric_conversion_and_fahrenheit():
    src = "---\ntitle: P\nservings: 2\n---\n\n@flour{1 1/2%cups}, @butter{1%stick}, @sugar{2%tbsp}, @meat{1%lb}. Bake at 350°F."
    out = scale_recipe(parse(src), metric=True)
    q = {i["name"]: i["quantity"] for i in out["ingredients"]}
    assert q == {"flour": "355 ml", "butter": "115 g", "sugar": "2 EL", "meat": "455 g"}
    text = "".join(i.get("value", "") for i in out["blocks"][0]["items"] if i["type"] == "text")
    assert "175 °C" in text


def test_aggregate_merges_kg_and_g():
    src = "---\ntitle: X\n---\n\n@Mehl{500%g} und @Mehl{1%kg} und @mehl{}"
    agg = aggregate_ingredients(parse(src)["blocks"])
    assert agg[0]["quantity"] == "1,5 kg"
    assert len(agg) == 2  # the one without amount stays separate


def test_range_scaling():
    src = "---\ntitle: X\nservings: 2\n---\n\n@Eier{2-3}"
    out = scale_recipe(parse(src), servings=4)
    assert out["ingredients"][0]["quantity"] == "4–6"


def test_fahrenheit_text():
    assert fahrenheit_to_celsius_text("bei 400 °F backen") == "bei 205 °C backen"


def test_recipe_times_canonical_keys_and_aliases():
    from app.scaling import recipe_times
    assert recipe_times({"prep time": "35 min", "cook time": "85 min"}) == {"active": 35, "cook": 85, "total": 120}
    assert recipe_times({"prep time": "30 min"}) == {"active": 30, "cook": None, "total": 30}
    assert recipe_times({"prep time": "30 min", "cook time": "1 h", "time required": "1 Tag"}) == {"active": 30, "cook": 60, "total": 1440}
    assert recipe_times({"active time": "10", "total time": "1h"}) == {"active": 10, "cook": None, "total": 60}
    assert recipe_times({}) == {"active": None, "cook": None, "total": None}


@pytest.mark.parametrize("x,unit,expected", [
    (1.5, "Zehen", "1 ½"), (0.5, "Stange", "½"), (1.5, "Tassen", "1 ½"), (2.25, "cm", "2 ¼"), (0.75, "Kugel", "¾"),
])
def test_count_like_units_use_fractions(x, unit, expected):
    assert format_number(x, unit) == expected


@pytest.mark.parametrize("amount,amount_max,unit,expected", [
    (10, None, "minutes", "10 Min."), (60, 75, "minutes", "60–75 Min."), (1, None, "hour", "1 Std."),
    (1.5, None, "hours", "1 ½ Std."), (30, None, "seconds", "30 Sek."), (1, None, "days", "1 Tag"),
    (2, None, "Tage", "2 Tage"), (20, None, "Minuten", "20 Min."), (5, None, "", "5 Min."),
])
def test_format_timer_german(amount, amount_max, unit, expected):
    from app.scaling import format_timer
    assert format_timer({"amount": amount, "amount_max": amount_max, "unit": unit}) == expected


def test_timers_in_scaled_recipe_are_german():
    out = scale_recipe(parse("---\ntitle: T\n---\n\nBacken ~{60-75%minutes}."))
    timer = next(i for i in out["blocks"][0]["items"] if i["type"] == "timer")
    assert timer["quantity"] == "60–75 Min."
