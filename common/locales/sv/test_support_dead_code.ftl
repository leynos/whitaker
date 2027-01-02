## Dämpningar av död kod inuti stödmoduler för integrationstester.

test_support_dead_code = `{ $lint }` döljer död kod i stödmodulen för integrationstestet `{ $file }`.
    .note = Cargo bygger varje integrationstest som en separat crate, så `dead_code` bedöms per importerande test; den här dämpningen döljer hjälpfunktioner som varje importör lämnar oanvända samt hjälpfunktioner som bara en importör använder.
    .note-dominating = Den här dämpningen sitter på ett rotelement i testharnessen och styr en stödmodul, så den omfattar även hjälpfunktioner som varje importör skulle kunna lämna oanvända.
    .help = Ta bort dämpningen och åtgärda varningarna om död kod som varje testmål rapporterar; flytta hjälpfunktioner för ett mål intill testet som använder dem.
