Feature: Recognize dead-code suppressions that govern integration-test support modules

  Scenario: A file-level allow in a shared support module is reported
    Given a crate rooted at "tests/e2e_traces.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: An expectation with a reason is reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "expect(dead_code, reason = \"shared\")" is found in a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: The unused group covers dead code
    Given a crate rooted at "tests/wrap/main.rs" in working directory "/w"
    When an authored attribute "allow(unused)" is found in a support module
    Then it is reported as a suppression of "unused"

  Scenario: A harness-root attribute that dominates a support module is reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found dominating a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: A harness-local attribute is not reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found on harness-local code
    Then it is not reported

  Scenario: Raising the level is not a suppression
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "warn(dead_code)" is found in a support module
    Then it is not reported

  Scenario: A Clippy lint of the same name is not a suppression
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(clippy::dead_code)" is found in a support module
    Then it is not reported

  Scenario: The warnings group is outside version one
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When an authored attribute "allow(warnings)" is found in a support module
    Then it is not reported

  Scenario: A macro-generated attribute is not reported
    Given a crate rooted at "tests/cli.rs" in working directory "/w"
    When a generated attribute "allow(dead_code)" is found in a support module
    Then it is not reported

  Scenario: A unit-test build of a library is out of scope
    Given a crate rooted at "src/lib.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is not reported

  Scenario: Parent-directory segments do not change the classification
    Given a crate rooted at "tests/../tests/smoke.rs" in working directory "/w"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is reported as a suppression of "dead_code"

  Scenario: A relative root is anchored at the working directory
    Given a crate rooted at "smoke.rs" in working directory "/w/tests"
    When an authored attribute "allow(dead_code)" is found in a support module
    Then it is reported as a suppression of "dead_code"
