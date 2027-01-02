## Wyciszenia martwego kodu wewnątrz modułów pomocniczych testów integracyjnych.

test_support_dead_code = `{ $lint }` ukrywa martwy kod w module pomocniczym testu integracyjnego `{ $file }`.
    .note = Cargo buduje każdy test integracyjny jako osobną skrzynkę, więc `dead_code` jest oceniany dla każdego importującego testu; to wyciszenie ukrywa funkcje pomocnicze pozostawiane bez użycia przez każdego importera oraz funkcje pomocnicze używane tylko przez jednego importera.
    .note-dominating = To wyciszenie znajduje się na elemencie głównym harnessu testowego i rządzi modułem pomocniczym, więc obejmuje także funkcje pomocnicze, które każdy importer mógłby pozostawić nieużywane.
    .help = Usuń wyciszenie i rozwiąż ostrzeżenia o martwym kodzie zgłaszane przez każdy cel testowy; przenieś funkcje pomocnicze jednego celu obok testu, który ich używa.
