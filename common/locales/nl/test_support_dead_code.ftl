## Onderdrukkingen van dode code in ondersteunende modules van integratietests.

test_support_dead_code = `{ $lint }` verbergt dode code in de ondersteunende module van de integratietest `{ $file }`.
    .note = Cargo bouwt elke integratietest als een aparte crate, dus `dead_code` wordt per importerende test beoordeeld; deze onderdrukking verbergt hulpfuncties die elke importeur ongebruikt laat, en hulpfuncties die maar één importeur gebruikt.
    .note-dominating = Deze onderdrukking staat op een wortelelement van de testharness en beheerst een ondersteunende module, dus dekt ook hulpfuncties die elke importeur ongebruikt zou kunnen laten.
    .help = Verwijder de onderdrukking en los de waarschuwingen over dode code op die elk testdoel meldt; verplaats hulpfuncties voor één doel naar de test die ze gebruikt.
