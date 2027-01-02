## Dead-code suppressions inside integration-test support modules.

# `file` is the support module's source file, relative to the working directory,
# and `lint` is the suppressing attribute as cited, for example `allow(dead_code)`.
test_support_dead_code = `{ $lint }` hides dead code in integration-test support module `{ $file }`.
    .note = Cargo builds each integration test as a separate crate, so `dead_code` is judged per importing test; this suppression hides helpers that every importer leaves unused as well as helpers only one importer uses.
    .note-dominating = This suppression sits on a harness-root item that governs a support module, so it covers helpers that every importer could leave unused.
    .help = Remove the suppression and resolve the dead-code warnings each test target reports; move single-target helpers next to the test that uses them.
