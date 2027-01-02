## Penekanan kode mati di dalam modul pendukung pengujian integrasi.

test_support_dead_code = `{ $lint }` menyembunyikan kode mati di modul pendukung pengujian integrasi `{ $file }`.
    .note = Cargo membangun setiap pengujian integrasi sebagai crate terpisah, sehingga `dead_code` dinilai per pengujian pengimpor; penekanan ini menyembunyikan fungsi pembantu yang dibiarkan tidak terpakai oleh setiap pengimpor maupun fungsi pembantu yang hanya dipakai satu pengimpor.
    .note-dominating = Penekanan ini berada pada elemen akar harness pengujian dan mengatur modul pendukung, sehingga mencakup fungsi pembantu yang mungkin dibiarkan tidak terpakai oleh setiap pengimpor.
    .help = Hapus penekanan dan selesaikan peringatan kode mati yang dilaporkan setiap target pengujian; pindahkan fungsi pembantu untuk satu target ke dekat pengujian yang memakainya.
