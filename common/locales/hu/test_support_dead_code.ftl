## Holt kód elnyomások integrációs teszt támogató moduljaiban.

test_support_dead_code = `{ $lint }` holt kódot rejt el a(z) `{ $file }` integrációs teszt támogató moduljában.
    .note = A Cargo minden integrációs tesztet külön crate-ként fordít, ezért a `dead_code` értékelése importáló tesztenként történik; ez az elnyomás elrejti azokat a segédfüggvényeket, amelyeket minden importáló kihasználatlanul hagy, valamint azokat is, amelyeket csak egy importáló használ.
    .note-dominating = Ez az elnyomás a teszt-harness gyökérelemén áll, és egy támogató modult szabályoz, ezért olyan segédfüggvényeket is lefed, amelyeket bármely importáló kihasználatlanul hagyhat.
    .help = Távolítsa el az elnyomást, és oldja fel a holt kódra vonatkozó figyelmeztetéseket, amelyeket az egyes tesztcélok jelentenek; az egyetlen célhoz tartozó segédfüggvényeket helyezze át a használó teszt mellé.
