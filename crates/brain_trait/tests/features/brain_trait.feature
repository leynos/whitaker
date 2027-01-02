Feature: brain_trait policy decides, orders and advises

  Scenario: A mixed trait at both warning boundaries is warned
    Given the default brain_trait configuration
    And a trait "Parser" with 18 required methods and 2 defaults
    And the default method "d0" has complexity 20
    And the default method "d1" has complexity 20
    And the trait "Parser" has an associated type "Output" and an associated const "VERSION"
    When the traits are finalized
    Then the finding for "Parser" has disposition "warn"
    And the primary message contains "20 methods (18 required, 2 default)"
    And the primary message contains "CC=40"
    And the numeric note for "Parser" names 22 total items and implementor burden 18

  Scenario: A trait one method short is a silent near miss
    Given the default brain_trait configuration
    And a trait "Near" with 19 required methods and 0 defaults
    When the traits are finalized
    Then the gate excludes "Near"
    And no finding is produced for "Near"

  Scenario: Thirty required methods escalate to deny
    Given the default brain_trait configuration
    And a trait "Wide" with 30 required methods and 0 defaults
    When the traits are finalized
    Then the finding for "Wide" has disposition "deny"
    And the escalation note names only "30 methods >= 30"

  Scenario: Thirty trivial default methods escalate with zero complexity
    Given the default brain_trait configuration
    And a trait "Defaults" with 0 required methods and 30 defaults
    And every default method has complexity 0
    When the traits are finalized
    Then the finding for "Defaults" has disposition "deny"
    And the numeric note for "Defaults" names 0 required methods and default method complexity CC=0

  Scenario: Excluded paths and crate names are never captured
    Given a brain_trait configuration with excluded_paths "demo::legacy" and excluded_crates "skip_crate"
    And an excluded trait "Legacy" at path "demo::legacy::Wide" with 30 required methods
    And an excluded trait "Skipped" in crate "skip_crate" with 30 required methods
    When the traits are finalized
    Then no finding is produced for "Legacy"
    And no finding is produced for "Skipped"
    And the capture port recorded no calls

  Scenario: Advice is omitted above the method cap
    Given a brain_trait configuration with max_methods_for_advice 2
    And a trait "Wide" with 20 required methods and 2 defaults
    And the default method "d0" has complexity 20
    And the default method "d1" has complexity 20
    When the traits are finalized
    Then the finding for "Wide" has disposition "warn"
    And the advice for "Wide" is omitted with 22 methods and cap 2

  Scenario: A zero advice cap disables advice
    Given a brain_trait configuration with max_methods_for_advice 0
    And a trait "Parser" with 19 required methods and 1 defaults
    And the default method "d0" has complexity 40
    When the traits are finalized
    Then the finding for "Parser" has disposition "warn"
    And the advice for "Parser" is disabled

  Scenario: Findings are emitted in definition-path order
    Given the default brain_trait configuration
    And warned traits at paths "demo::b::Beta" and "demo::a::Alpha" captured in reverse order
    When the traits are finalized
    Then the findings are ordered "demo::a::Alpha,demo::b::Beta"

  Scenario: Generated items are excluded from every metric
    Given the default brain_trait configuration
    And a trait "Gen" with 18 required methods and 2 defaults
    And the default method "d0" has complexity 20 and is generated
    And the default method "d1" has complexity 20 and is generated
    And a generated default method "g" has complexity 100
    When the traits are finalized
    Then the gate excludes "Gen"
    And no finding is produced for "Gen"
