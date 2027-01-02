## Potlačení mrtvého kódu uvnitř podpůrných modulů integračních testů.

test_support_dead_code = `{ $lint }` skrývá mrtvý kód v podpůrném modulu integračního testu `{ $file }`.
    .note = Cargo sestavuje každý integrační test jako samostatný crate, takže `dead_code` se posuzuje pro každý importující test zvlášť; toto potlačení skrývá pomocné funkce, které každý importér ponechává nepoužité, i pomocné funkce, které používá jen jeden importér.
    .note-dominating = Toto potlačení je na kořenovém prvku testovacího harnessu a řídí podpůrný modul, takže pokrývá i pomocné funkce, které by každý importér mohl ponechat nepoužité.
    .help = Odstraňte potlačení a vyřešte varování o mrtvém kódu, která hlásí každý cíl testu; přesuňte pomocné funkce pro jeden cíl vedle testu, který je používá.
