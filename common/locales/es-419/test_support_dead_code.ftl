## Supresiones de código muerto dentro de módulos de soporte de pruebas de integración.

test_support_dead_code = `{ $lint }` oculta código muerto en el módulo de soporte de la prueba de integración `{ $file }`.
    .note = Cargo compila cada prueba de integración como un crate independiente, por lo que `dead_code` se evalúa por prueba importadora; esta supresión oculta funciones auxiliares que cada importador deja sin usar, así como funciones auxiliares que solo usa un importador.
    .note-dominating = Esta supresión está en un elemento raíz del arnés y rige un módulo de soporte, por lo que cubre también las funciones auxiliares que cada importador podría dejar sin usar.
    .help = Quite la supresión y resuelva las advertencias de código muerto que informa cada destino de prueba; mueva las funciones auxiliares de un solo destino junto a la prueba que las usa.
