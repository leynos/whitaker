Feature: Async-trait family index
  The family index records dyn-backed async interface families for one crate,
  derives which traits must stay dyn-compatible, and pairs dyn-facing traits
  with their native siblings and blanket adapters.

  Scenario: A supertrait that is not a recorded trait is rejected
    Given a trait named Tool in module app
    And Tool declares supertrait Missing
    When the family index is built
    Then the build is rejected for the unknown key Missing

  Scenario: A key recorded as both a trait and an impl is rejected
    Given a trait named Tool in module app
    And the key of Tool is also recorded as an impl of Tool
    When the family index is built
    Then the build is rejected for a duplicate key

  Scenario: Recorded dyn uses are read back in order
    Given a trait named Database in module db
    And Database is used as dyn at site 7
    And Database is used as dyn at site 3
    When the family index is built
    Then Database has dyn use sites 3 and 7

  Scenario: A dyn-used trait makes its supertraits dyn-required
    Given a trait named Database in module db
    And a trait named ConversationStore in module db
    And Database declares supertrait ConversationStore
    And Database is used as dyn at site 1
    When the family index is built
    Then Database is dyn-required
    And ConversationStore is dyn-required

  Scenario: Supertrait inheritance is followed transitively
    Given a trait named Tool in module tools
    And a trait named Describe in module tools
    And a trait named Named in module tools
    And Tool declares supertrait Describe
    And Describe declares supertrait Named
    And Tool is used as dyn at site 1
    When the family index is built
    Then Named is dyn-required

  Scenario: A trait with no dyn use is not dyn-required
    Given a trait named Database in module db
    And a trait named SuccessEvaluator in module eval
    And Database is used as dyn at site 1
    When the family index is built
    Then SuccessEvaluator is not dyn-required

  Scenario: A complete ADR 0006 family is recognized
    Given a trait named McpTransport in module mcp
    And a trait named NativeMcpTransport in module mcp
    And a blanket impl of McpTransport bounded by NativeMcpTransport
    And a concrete impl of McpTransport for StdioTransport
    When the family index is built
    Then the native sibling of McpTransport is NativeMcpTransport
    And McpTransport has 1 blanket adapter
    And McpTransport has 1 type-parameter impl and 1 concrete impl

  Scenario: A native trait in another module is not a sibling by default
    Given a trait named Tool in module tools
    And a trait named NativeTool in module native
    And a blanket impl of Tool bounded by NativeTool
    When the family index is built
    Then Tool has no native sibling
    And Tool has 0 blanket adapters

  Scenario: Cross-module matching records an ambiguous sibling
    Given cross-module siblings are allowed
    And a trait named Tool in module tools
    And a trait named NativeTool in module native
    And a trait named NativeTool in module legacy
    When the family index is built
    Then the native sibling of Tool is ambiguous
    And an ambiguous-sibling anomaly is recorded for Tool

  Scenario: An empty index builds with nothing dyn-required
    Given no facts
    When the family index is built
    Then no trait is dyn-required
    And no anomaly is recorded
