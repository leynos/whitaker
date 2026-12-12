Feature: brain_type policy decides, orders and advises

  Scenario: A complex, incohesive type with a brain method is warned
    Given the default brain_type configuration
    And a subject "Parser" with methods "parse_all", "emit" and "reset"
    And the method "parse_all" has complexity 31 and spans 96 lines
    And the methods "emit" and "reset" have complexity 20 and 23
    And the methods form 2 cohesion components
    When the subject is finalized
    Then the finding for "Parser" has disposition "warn"
    And the primary message contains "WMC=74"
    And the primary message contains "LCOM4=2"

  Scenario: Weighted complexity alone escalates the type
    Given the default brain_type configuration
    And a subject "Hub" with twelve methods of complexity 9
    And no method spans 80 lines
    And the methods form 1 cohesion components
    When the subject is finalized
    Then the finding for "Hub" has disposition "deny"
    And the escalation note names only "WMC >= 100"

  Scenario: Low cohesion alone does not report a type
    Given the default brain_type configuration
    And a subject "Colour" with four methods of complexity 2
    And the methods form 4 cohesion components
    When the subject is finalized
    Then no finding is produced for "Colour"

  Scenario: A cohesive, complex type is analysed but not reported
    Given the default brain_type configuration
    And a subject "Engine" with methods of complexity 30, 30, 20 and 19
    And only the first method of complexity 30 spans 90 lines
    And the methods form 1 cohesion components
    When the subject is finalized
    Then the gate admits "Engine"
    And no finding is produced for "Engine"

  Scenario: A type with no methods is not analysed under positive thresholds
    Given the default brain_type configuration
    And a subject "Plain" with no methods
    When the subject is finalized
    Then the gate excludes "Plain"
    And no finding is produced for "Plain"

  Scenario: A zero escalation threshold admits even a type with no methods
    Given a brain_type configuration with wmc_deny 0
    And a subject "Plain" with no methods
    When the subject is finalized
    Then the gate admits "Plain"
    And the finding for "Plain" has disposition "deny"

  Scenario: Advice is omitted above the method cap
    Given a brain_type configuration with max_methods_for_advice 3
    And a subject "Wide" with methods of complexity 30, 15, 10 and 10
    And the method of complexity 30 spans 96 lines
    And the methods form 2 cohesion components
    When the subject is finalized
    Then the finding for "Wide" has disposition "warn"
    And the advice for "Wide" is omitted with 4 methods and cap 3

  Scenario: A zero advice cap disables advice
    Given a brain_type configuration with max_methods_for_advice 0
    And the warned subject "Parser" from the first scenario
    When the subject is finalized
    Then the advice for "Parser" is disabled

  Scenario: Findings are emitted in definition-path order
    Given the default brain_type configuration
    And warned subjects "demo::b::Beta" and "demo::a::Alpha" captured in that order
    When the subject is finalized
    Then the findings are ordered "demo::a::Alpha,demo::b::Beta"
