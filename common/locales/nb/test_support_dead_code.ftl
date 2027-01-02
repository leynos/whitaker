## Undertrykkelser av død kode i støttemoduler for integrasjonstester.

test_support_dead_code = `{ $lint }` skjuler død kode i støttemodulen for integrasjonstesten `{ $file }`.
    .note = Cargo bygger hver integrasjonstest som en egen crate, så `dead_code` vurderes per importerende test; denne undertrykkelsen skjuler hjelpefunksjoner som hver importør lar stå ubrukt, og hjelpefunksjoner som bare én importør bruker.
    .note-dominating = Denne undertrykkelsen sitter på et rotelement i testrammen og styrer en støttemodul, så den dekker også hjelpefunksjoner som hver importør kan la stå ubrukt.
    .help = Fjern undertrykkelsen og løs advarslene om død kode som hvert testmål rapporterer; flytt hjelpefunksjoner for ett mål ved siden av testen som bruker dem.
