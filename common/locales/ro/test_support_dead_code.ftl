## Suprimări de cod mort în interiorul modulelor de suport ale testelor de integrare.

test_support_dead_code = `{ $lint }` ascunde cod mort în modulul de suport al testului de integrare `{ $file }`.
    .note = Cargo compilează fiecare test de integrare ca un crate separat, astfel încât `dead_code` este evaluat pentru fiecare test importator; această suprimare ascunde funcțiile auxiliare pe care fiecare importator le lasă neutilizate, precum și funcțiile auxiliare pe care le folosește doar un singur importator.
    .note-dominating = Această suprimare se află pe un element rădăcină al harness-ului de testare și guvernează un modul de suport, deci acoperă și funcțiile auxiliare pe care fiecare importator le-ar putea lăsa neutilizate.
    .help = Eliminați suprimarea și rezolvați avertismentele de cod mort raportate de fiecare țintă de test; mutați funcțiile auxiliare pentru o singură țintă lângă testul care le folosește.
