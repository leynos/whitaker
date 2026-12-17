Feature: Shared rewrite fixture corpus

  Scenario: Every primary fixture is internally consistent
    Given the primary fixture corpus
    When the corpus check runs
    Then every fixture's declared edits reproduce its expected output exactly
    And every capture's text, range, and digests agree

  Scenario: A corrupted expected output is reported precisely
    Given a copy of fixture "own001-clone-only-borrow" whose expected output has one changed byte
    When the corpus check runs on the copy
    Then the check fails naming file "src/lib.rs" and the differing offset

  Scenario: The checker profiles are distinguishable on this toolchain
    Given the pinned toolchain
    When the capability probe runs
    Then the control package is accepted by both profiles
    And the nll profile rejects the canary with exactly "E0499"
    And the polonius-next profile accepts the canary

  Scenario: The conditional lookup fixture is Polonius-only
    Given fixture "bor001-conditional-lookup"
    When both checker profiles compile its expected output
    Then nll rejects it with error code "E0499"
    And polonius-next accepts it
