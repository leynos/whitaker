## Unterdrückungen von totem Code in Support-Modulen von Integrationstests.

test_support_dead_code = `{ $lint }` verbirgt toten Code im Support-Modul des Integrationstests `{ $file }`.
    .note = Cargo baut jeden Integrationstest als eigene Crate, daher wird `dead_code` pro importierendem Test beurteilt; diese Unterdrückung verbirgt Hilfsfunktionen, die jeder Importeur ungenutzt lässt, ebenso wie Hilfsfunktionen, die nur ein Importeur verwendet.
    .note-dominating = Diese Unterdrückung steht auf einem Element der Harness-Wurzel und regelt ein Support-Modul, daher deckt sie auch Hilfsfunktionen ab, die jeder Importeur ungenutzt lassen könnte.
    .help = Entfernen Sie die Unterdrückung und beheben Sie die Warnungen zu totem Code, die jedes Testziel meldet; verschieben Sie Hilfsfunktionen für ein einzelnes Ziel neben den Test, der sie verwendet.
