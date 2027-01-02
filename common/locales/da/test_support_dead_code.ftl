## Undertrykkelser af død kode i støttemoduler for integrationstests.

test_support_dead_code = `{ $lint }` skjuler død kode i støttemodulet for integrationstesten `{ $file }`.
    .note = Cargo bygger hver integrationstest som en separat crate, så `dead_code` vurderes pr. importerende test; denne undertrykkelse skjuler hjælpefunktioner, som hver importør efterlader ubrugte, samt hjælpefunktioner, som kun én importør bruger.
    .note-dominating = Denne undertrykkelse sidder på et rod-element i testrammen og styrer et støttemodul, så den dækker også hjælpefunktioner, som hver importør kunne lade stå ubrugte.
    .help = Fjern undertrykkelsen, og løs de advarsler om død kode, som hvert testmål rapporterer; flyt hjælpefunktioner til ét mål hen ved den test, der bruger dem.
