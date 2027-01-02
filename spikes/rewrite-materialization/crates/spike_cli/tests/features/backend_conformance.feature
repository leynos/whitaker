Feature: Backend conformance pipeline

  Scenario: A faithful backend passes every primary fixture
    Given the double-replay backend
    When the pipeline runs every primary fixture
    Then every fixture passes every gate
    And the report records confidence "review_required" for "bor002-remove-reinsert"

  Scenario: A faithful backend rejects a stale capture identically
    Given the double-replay backend
    And the rejection fixture "own001-stale-snippet"
    When the pipeline runs that fixture
    Then the fixture passes with diagnostic key "spike.capture.stale.snippet" for capture "binding"
    And the pipeline stopped after comparing outcomes

  Scenario: A backend that ignores a stale capture is rejected
    Given the double-stale-blind backend
    And the rejection fixture "own001-stale-snippet"
    When the pipeline runs that fixture
    Then the fixture fails because a plan was produced where a rejection was expected

  Scenario: A backend that reports the wrong stale kind is rejected
    Given the double-wrong-kind backend
    And the rejection fixture "own001-stale-snippet"
    When the pipeline runs that fixture
    Then the fixture fails because the diagnostic key differs from the manifest

  Scenario: A backend that widens an edit is rejected before application
    Given the double-widening backend
    When the pipeline runs fixture "own002-owned-param"
    Then the fixture fails because the edit-range set differs from the manifest
    And no rewritten source was produced

  Scenario: Overlapping edits are detected before application
    Given the double-overlapping backend
    When the pipeline runs fixture "bor002-remove-reinsert"
    Then the fixture fails with a shared-start conflict between two edits in one file

  Scenario: A backend is given only the declared source files
    Given the double-source-auditor backend
    When the pipeline runs fixture "own002-owned-param"
    Then the backend reports that it received exactly the four declared files

  Scenario: A crashing backend is reported, not propagated
    Given the double-panicking backend
    When the pipeline runs fixture "own001-clone-only-borrow"
    Then the fixture fails because the backend process exited abnormally
    And the harness itself exits normally
