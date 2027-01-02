## Supressões de código morto dentro de módulos de suporte de testes de integração.

test_support_dead_code = `{ $lint }` oculta código morto no módulo de suporte do teste de integração `{ $file }`.
    .note = O Cargo compila cada teste de integração como um crate separado, então `dead_code` é avaliado por teste importador; esta supressão oculta funções auxiliares que cada importador deixa sem uso, bem como funções auxiliares que apenas um importador usa.
    .note-dominating = Esta supressão está em um elemento raiz do harness de teste e governa um módulo de suporte, portanto cobre também funções auxiliares que cada importador poderia deixar sem uso.
    .help = Remova a supressão e resolva os avisos de código morto que cada alvo de teste relata; mova as funções auxiliares de um único alvo para perto do teste que as usa.
