## Kuolleen koodin vaimennukset integraatiotestien tukimoduuleissa.

test_support_dead_code = `{ $lint }` piilottaa kuolleen koodin integraatiotestin tukimoduulissa `{ $file }`.
    .note = Cargo kääntää jokaisen integraatiotestin omana crate-naan, joten `dead_code` arvioidaan jokaisen sitä tuovan testin kohdalla erikseen; tämä vaimennus piilottaa apufunktiot, jotka jokainen tuoja jättää käyttämättömiksi, sekä apufunktiot, joita vain yksi tuoja käyttää.
    .note-dominating = Tämä vaimennus sijaitsee testiajurin juurielementissä ja hallitsee tukimoduulia, joten se kattaa myös apufunktiot, jotka jokainen tuoja voisi jättää käyttämättömiksi.
    .help = Poista vaimennus ja korjaa kuolleen koodin varoitukset, jotka kukin testikohde raportoi; siirrä yhden kohteen apufunktiot sen testin viereen, joka niitä käyttää.
