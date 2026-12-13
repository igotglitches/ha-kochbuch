//! Generic example recipes, created only on request ("Beispielrezepte anlegen").
//!
//! They exercise the features worth testing on a fresh install: servings and form scaling, sections,
//! notes, fixed amounts, optional ingredients, timers and US units with Fahrenheit.

pub const SAMPLES: [(&str, &str); 4] = [
    (
        "pfannkuchen",
        r#"---
title: Pfannkuchen
status: bewährt
tags: [vegetarisch]
servings: 4
prep time: 25 min
cook time: 20 min
---

Gib @Mehl{250%g}, @Milch{500%ml}, @Eier{4} und @Salz{=1%Prise} in eine #Rührschüssel{} und verrühre alles mit dem #Schneebesen{} zu einem glatten Teig.

Lass den Teig ~{20%Minuten} quellen.

Erhitze etwas @Butter{30%g} in einer #Pfanne{} bei mittlerer Hitze. Gib eine Kelle Teig hinein und backe den Pfannkuchen, bis die Unterseite goldbraun ist.

Wende ihn und backe die zweite Seite ~{1%Minute}.

> Süß mit Zucker und Zimt oder herzhaft mit Käse und Schinken servieren.
"#,
    ),
    (
        "ruehrkuchen",
        r#"---
title: Einfacher Rührkuchen
status: standard
tags: [Kuchen & Dessert, vegetarisch, Ofen]
servings: 12 Stücke
form: Springform rund 26
prep time: 20 min
cook time: 50 min
time required: 1 h 40 min
---

= Teig

Heize den Ofen auf 180 °C Ober-/Unterhitze vor. Fette die #Springform{} mit etwas @Butter{10%g} ein.

Schlage @weiche Butter{250%g} mit @Zucker{200%g} und @Vanillezucker{1%Pck.} schaumig.

Rühre @Eier{4} einzeln unter, jeweils etwa ~{30%Sekunden}.

Mische @Mehl{300%g} mit @Backpulver{1%Pck.} und rühre es abwechselnd mit @Milch{100%ml} unter.

= Backen

Fülle den Teig in die Form und backe ihn ~{50%Minuten}, bis an einem Holzstäbchen kein Teig mehr klebt.

Lass den Kuchen ~{30%Minuten} in der Form abkühlen.

> Variante: 2 EL Kakao unter die Hälfte des Teigs rühren und als Marmorkuchen backen.
"#,
    ),
    (
        "kartoffelsuppe",
        r#"---
title: Kartoffelsuppe
status: ausprobiert
tags: [Suppe, vegetarisch]
servings: 4
prep time: 30 min
cook time: 25 min
source: Grundrezept
---

Schäle @mehligkochende Kartoffeln{1%kg}, @Möhren{2} und @Zwiebel{1}(gewürfelt) und schneide alles in Würfel.

Dünste die Zwiebel in @Butter{2%EL} in einem großen #Topf{} glasig.

Gib Kartoffeln und Möhren dazu und gieße mit @Gemüsebrühe{1,2%l} auf. Koche alles ~{20%Minuten}, bis die Kartoffeln weich sind.

Püriere die Suppe mit dem #Pürierstab{} grob und rühre @Sahne{100%ml} unter. Schmecke mit @Salz{}, @Pfeffer{} und @?Muskatnuss{1%Prise} ab.

Bestreue die Suppe mit @?Petersilie{1/2%Bund}(gehackt).
"#,
    ),
    (
        "american-pancakes",
        r#"---
title: American Pancakes
status: gesammelt
tags: [Frühstück, vegetarisch, Amerikanisch]
servings: 2
prep time: 20 min
source: https://example.com/pancakes
---

Whisk @flour{1 1/2%cups}, @sugar{2%tbsp}, @baking powder{2%tsp} and a pinch of @salt{} in a large bowl.

Add @milk{1 1/4%cups}, @egg{1} and @melted butter{3%tbsp} and stir until just combined.

Cook on a griddle preheated to 375°F, about ~{2%minutes} per side.
"#,
    ),
];
