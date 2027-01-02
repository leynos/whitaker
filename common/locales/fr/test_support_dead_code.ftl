## Suppressions de code mort dans les modules de support des tests d’intégration.

test_support_dead_code = `{ $lint }` masque du code mort dans le module de support du test d’intégration `{ $file }`.
    .note = Cargo compile chaque test d’intégration comme un crate distinct, si bien que `dead_code` est évalué pour chaque test importateur ; cette suppression masque les fonctions auxiliaires que chaque importateur laisse inutilisées, ainsi que celles qu’un seul importateur utilise.
    .note-dominating = Cette suppression figure sur un élément racine du harnais et régit un module de support ; elle couvre donc aussi les fonctions auxiliaires que chaque importateur pourrait laisser inutilisées.
    .help = Retirez la suppression et corrigez les avertissements de code mort que chaque cible de test signale ; déplacez les fonctions auxiliaires propres à une cible à côté du test qui les utilise.
