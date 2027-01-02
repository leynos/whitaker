## Soppressioni di codice morto all’interno dei moduli di supporto dei test di integrazione.

test_support_dead_code = `{ $lint }` nasconde codice morto nel modulo di supporto del test di integrazione `{ $file }`.
    .note = Cargo compila ogni test di integrazione come un crate separato, quindi `dead_code` viene valutato per ogni test importatore; questa soppressione nasconde le funzioni ausiliarie che ogni importatore lascia inutilizzate e quelle usate da un solo importatore.
    .note-dominating = Questa soppressione si trova su un elemento radice dell’harness di test e governa un modulo di supporto, quindi copre anche le funzioni ausiliarie che ogni importatore potrebbe lasciare inutilizzate.
    .help = Rimuovere la soppressione e risolvere gli avvisi di codice morto segnalati da ogni obiettivo di test; spostare le funzioni ausiliarie di un solo obiettivo accanto al test che le usa.
