Feature: Paragraph I/O summaries

  Statement facts compose into a paragraph summary that reports what the
  paragraph needs from outside and what it changes outside.

  Scenario: A later statement consumes an earlier definition
    Given a statement that defines a and reads seed
    And a statement that defines b and reads a
    When the statements are summarized in order
    Then the paragraph inputs are seed
    And the paragraph defines a and b

  Scenario: Modifying an outside local makes it an input and an external
  modification
    Given a statement that modifies items as a method receiver
    When the statements are summarized in order
    Then the paragraph inputs are items
    And the paragraph externally modifies items

  Scenario: Modifying a local the paragraph defined stays internal
    Given a statement that defines v without reading anything
    And a statement that modifies v as a method receiver
    When the statements are summarized in order
    Then the paragraph has no external modifications

  Scenario: Overwriting an outside local is an output, not an input
    Given a statement that kills total and reads seed
    And a statement that defines out and reads total
    When the statements are summarized in order
    Then the paragraph inputs are seed
    And the paragraph externally overwrites total