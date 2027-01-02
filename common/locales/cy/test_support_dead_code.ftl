## Ataliadau cod marw y tu mewn i fodiwlau cymorth profion integreiddio.

test_support_dead_code = Mae `{ $lint }` yn cuddio cod marw ym modiwl cymorth prawf integreiddio `{ $file }`.
    .note = Mae Cargo yn adeiladu pob prawf integreiddio fel crate ar wahân, felly mae `dead_code` yn cael ei farnu fesul prawf sy’n mewngludo; mae’r ataliad hwn yn cuddio swyddogaethau gynorthwyol y mae pob mewngludwr yn eu gadael heb eu defnyddio yn ogystal â rhai nad oes ond un mewngludwr yn eu defnyddio.
    .note-dominating = Mae’r ataliad hwn ar eitem gwraidd y haen brofi ac mae’n llywodraethu modiwl cymorth, felly mae’n cuddio swyddogaethau gynorthwyol y gallai pob mewngludwr eu gadael heb eu defnyddio.
    .help = Tynnwch yr ataliad a datryswch y rhybuddion cod marw y mae pob targed prawf yn eu hadrodd; symudwch swyddogaethau gynorthwyol un targed nesaf at y prawf sy’n eu defnyddio.
