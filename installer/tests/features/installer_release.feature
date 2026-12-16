Feature: Release archive packaging
  Each Whitaker release executable is packaged into a binstall-compatible
  archive for distribution via GitHub Releases. Unix targets use .tgz
  archives; Windows uses .zip. The package is named in every scenario so the
  installer and the root CLI are told apart.

  Scenario: Archive filename uses tgz for Linux target
    Given package "whitaker-installer", version "0.2.1" and target "x86_64-unknown-linux-gnu"
    When the archive filename is computed
    Then the archive filename is "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1.tgz"

  Scenario: Archive filename uses zip for Windows target
    Given package "whitaker-installer", version "0.2.1" and target "x86_64-pc-windows-msvc"
    When the archive filename is computed
    Then the archive filename is "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1.zip"

  Scenario: Archive contains correct directory structure for Unix
    Given package "whitaker-installer", version "0.2.1" and target "x86_64-unknown-linux-gnu"
    And a fake installer binary exists
    When the installer is packaged
    Then the archive contains "whitaker-installer-x86_64-unknown-linux-gnu-v0.2.1/whitaker-installer"

  Scenario: Windows archive contains exe binary
    Given package "whitaker-installer", version "0.2.1" and target "x86_64-pc-windows-msvc"
    And a fake installer binary exists
    When the installer is packaged
    Then the archive contains "whitaker-installer-x86_64-pc-windows-msvc-v0.2.1/whitaker-installer.exe"

  Scenario: Archive filename matches binstall pkg-url template
    Given package "whitaker-installer", version "0.2.1" and target "aarch64-apple-darwin"
    When the archive filename is computed
    Then the binstall pkg-url ends with the archive filename

  Scenario: Packaging rejects missing binary
    Given package "whitaker-installer", version "0.2.1" and target "x86_64-unknown-linux-gnu"
    And the binary path does not exist
    When packaging is attempted
    Then a packaging error is returned

  Scenario: Root CLI archive filename uses tgz for Linux target
    Given package "whitaker", version "0.4.0" and target "x86_64-unknown-linux-gnu"
    When the archive filename is computed
    Then the archive filename is "whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz"

  Scenario: Root CLI Windows archive contains the exe binary
    Given package "whitaker", version "0.4.0" and target "x86_64-pc-windows-msvc"
    And a fake binary exists
    When the binary is packaged
    Then the archive contains "whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe"

  Scenario: Installer archive is unchanged by the root CLI support
    Given package "whitaker-installer", version "0.4.0" and target "aarch64-apple-darwin"
    And a fake binary exists
    When the binary is packaged
    Then the archive contains "whitaker-installer-aarch64-apple-darwin-v0.4.0/whitaker-installer"

  Scenario: A version that escapes the output directory is refused
    Given package "whitaker" and target "x86_64-unknown-linux-gnu"
    When the release version "../0.4.0" is parsed
    Then an invalid release version error names "../0.4.0"
