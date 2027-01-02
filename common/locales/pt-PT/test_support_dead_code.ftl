## Supressões de código morto dentro de módulos de suporte de testes de integração.

test_support_dead_code = `{ $lint }` oculta código morto no módulo de suporte do teste de integração `{ $file }`.
    .note = O Cargo compila cada teste de integração como uma crate separada, pelo que `dead_code` é avaliado por teste importador; esta supressão oculta funções auxiliares que cada importador deixa sem uso, bem como funções auxiliares que apenas um importador utiliza.
    .note-dominating = Esta supressão está num elemento raiz do harness de teste e governa um módulo de suporte, pelo que abrange também funções auxiliares que cada importador poderia deixar sem uso.
    .help = Remover a supressão e resolver os avisos de código morto que cada alvo de teste relata; mover as funções auxiliares de um só alvo para junto do teste que as utiliza.
