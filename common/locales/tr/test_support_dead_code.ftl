## Entegrasyon testi destek modülleri içindeki ölü kod bastırmaları.

test_support_dead_code = `{ $lint }`, entegrasyon testi destek modülü `{ $file }` içindeki ölü kodu gizler.
    .note = Cargo her entegrasyon testini ayrı bir crate olarak derler, bu yüzden `dead_code` her içe aktaran test için ayrı değerlendirilir; bu bastırma, her içe aktaranın kullanılmadan bıraktığı yardımcı işlevleri ve yalnızca tek bir içe aktaranın kullandığı yardımcı işlevleri gizler.
    .note-dominating = Bu bastırma test donanımının kök öğesinde yer alır ve bir destek modülünü yönetir, bu nedenle her içe aktaranın kullanılmadan bırakabileceği yardımcı işlevleri de kapsar.
    .help = Bastırmayı kaldırın ve her test hedefinin bildirdiği ölü kod uyarılarını giderin; tek hedefe özgü yardımcı işlevleri onları kullanan testin yanına taşıyın.
