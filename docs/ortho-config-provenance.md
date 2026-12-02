# OrthoConfig documentation provenance

The OrthoConfig guides were imported byte-for-byte before designing Whitaker's
CLI configuration integration. Each release section records the immutable
upstream source, the imported destination, and the SHA-256 of both. Planned or
unreleased capabilities in those guides are not part of any adoption.

## v0.12.0 provenance

| Field         | Value                                      |
| ------------- | ------------------------------------------ |
| Repository    | `leynos/ortho-config`                      |
| Tag           | `v0.12.0`                                  |
| Tag object    | `33317381aeab22b4639aa1733658b1c23e2baa2a` |
| Peeled commit | `00d273c3bf3fa0b8009195c67be354df907c4a41` |

| Upstream path at the commit       | Imported path                                          | SHA-256                                                            |
| --------------------------------- | ------------------------------------------------------ | ------------------------------------------------------------------ |
| `docs/users-guide.md`             | `docs/ortho-config-users-guide-v0-12-0.md`             | `cf9bfb6f8d1b51a6153cca43d1c3b11d1ce9078a62e1163e7d889772bd5e7eaf` |
| `docs/v0-12-0-migration-guide.md` | `docs/ortho-config-v0-12-0/v0-12-0-migration-guide.md` | `1df1d8a62835f0208af65ea88121fb4c6a8a2c174bfe1e8a679077a9d77447e1` |
| `docs/v0-11-0-migration-guide.md` | `docs/ortho-config-v0-12-0/v0-11-0-migration-guide.md` | `b19d19d05c644829585e5e78f7972d7d68487ff35501695890ea4fddad5f98da` |

The fetched tag object and peeled commit match the values recorded above, the
imported bytes match the upstream blobs, and the SHA-256 values were computed
from the imported files. The matching Git blob IDs are `573572a0` for the
user's guide, `7d5c3084` for the v0.12.0 migration guide, and `ce3e1bed` for
the v0.11.0 migration guide. The v0.11.0 guide is imported because it is the
intervening release guide and the v0.12.0 user's guide links to it.

The existing v0.10.0 user's guide already occupies
`docs/ortho-config-users-guide.md`, so the v0.12.0 guide is stored as
`docs/ortho-config-users-guide-v0-12-0.md`. The
`docs/ortho-config-v0-12-0/users-guide.md` symlink points at it, which keeps
the migration guide's unchanged `users-guide.md` relative links resolving to
the v0.12.0 guide. The root-level `ortho-config-v0-12-0-migration-guide.md` and
`v0-12-0-migration-guide.md` files are compatibility entry points, following
the v0.10.0 convention.

Relative-link mappings for the v0.12.0 set:

| Link target                    | Destination                                              | Resolution                                                    |
| ------------------------------ | -------------------------------------------------------- | ------------------------------------------------------------- |
| `users-guide.md`               | `docs/ortho-config-v0-12-0/users-guide.md`               | Symlink to the imported v0.12.0 guide                         |
| `v0-12-0-migration-guide.md`   | `docs/ortho-config-v0-12-0/v0-12-0-migration-guide.md`   | Imported guide                                                |
| `v0-11-0-migration-guide.md`   | `docs/ortho-config-v0-12-0/v0-11-0-migration-guide.md`   | Imported intervening guide                                    |
| `v0-10-0-migration-guide.md`   | `docs/ortho-config-v0-12-0/v0-10-0-migration-guide.md`   | Entry point to `docs/ortho-config/v0-10-0-migration-guide.md` |
| `v0-9-0-migration-guide.md`    | `docs/ortho-config-v0-12-0/v0-9-0-migration-guide.md`    | Entry point to the upstream v0.12.0 tag                       |
| `adrs/adr-0029-...`            | `docs/ortho-config-v0-12-0/adrs/adr-0029-...md`          | Entry point to the upstream v0.12.0 tag                       |
| `adrs/adr-0016-...`            | `docs/ortho-config-v0-12-0/adrs/adr-0016-...md`          | Entry point to the upstream v0.12.0 tag                       |
| `adrs/adr-0004-...`            | `docs/ortho-config-v0-12-0/adrs/adr-0004-...md`          | Entry point to the upstream v0.12.0 tag                       |
| `developers-guide.md`          | `docs/ortho-config-v0-12-0/developers-guide.md`          | Entry point to the upstream v0.12.0 tag                       |
| `cargo-orthohelp-api-guide.md` | `docs/ortho-config-v0-12-0/cargo-orthohelp-api-guide.md` | Entry point to the upstream v0.12.0 tag                       |
| `cargo-orthohelp-design.md`    | `docs/ortho-config-v0-12-0/cargo-orthohelp-design.md`    | Entry point to the upstream v0.12.0 tag                       |
| `../ortho_l10n/README.md`      | `docs/ortho_l10n/README.md`                              | Existing symlink to the top-level compatibility README        |
| `../README.md`                 | `docs/README.md`                                         | Unresolved; the upstream repository README is not imported    |
| `../CHANGELOG.md`              | `docs/CHANGELOG.md`                                      | Entry point to the upstream v0.12.0 changelog                 |
| `../examples/hello_world/`     | `docs/examples/hello_world/`                             | Entry point to the upstream v0.12.0 example                   |

The mappings above apply when the guide is opened through the versioned
`docs/ortho-config-v0-12-0/users-guide.md` symlink. The root-level
`docs/ortho-config-users-guide-v0-12-0.md` copy resolves its
`v0-12-0-migration-guide.md`, `v0-11-0-migration-guide.md`,
`v0-10-0-migration-guide.md`, `v0-9-0-migration-guide.md`, `adrs/adr-0029-...`,
`cargo-orthohelp-api-guide.md`, and `cargo-orthohelp-design.md` links through
the root compatibility entry points. Its `developers-guide.md` link resolves to
Whitaker's own developer's guide because the root path is already taken, so a
reader who wants the OrthoConfig guide should use the versioned symlink. The
`../CHANGELOG.md` and `../examples/hello_world/` links resolve through the
root-level entry points recorded above. Only the `../README.md` anchor remains
unresolved because the upstream repository README is not imported.

## v0.10.0 provenance

The v0.10.0 guides describe the released v0.10.0 API only; planned or
unreleased capabilities in those guides are not part of that adoption.

| Field         | Value                                      |
| ------------- | ------------------------------------------ |
| Repository    | `leynos/ortho-config`                      |
| Tag           | `v0.10.0`                                  |
| Tag object    | `996e5a1c9f22ace4f55bf5dcc196d2c0524262bf` |
| Peeled commit | `38812c563e3953a490e3efc202609f37e21a0517` |

| Upstream path at the commit       | Imported path                                  | SHA-256                                                            |
| --------------------------------- | ---------------------------------------------- | ------------------------------------------------------------------ |
| `docs/users-guide.md`             | `docs/ortho-config-users-guide.md`             | `84d1c97b77024224dc9220a12d4b749205d9bb2db54849185da21c969dda5575` |
| `docs/v0-10-0-migration-guide.md` | `docs/ortho-config/v0-10-0-migration-guide.md` | `b5331aa6cfcc07b3dcd188c620db98d0a1a1f13b0c8ef96d88913d701bca25bf` |

The fetched tag object and peeled commit match the values recorded above. Each
imported file's Git blob ID also matches the corresponding path at the peeled
commit, and the SHA-256 values above were computed from the imported files.

The repository already has a different `docs/users-guide.md`, so the migration
guide is stored under `docs/ortho-config/` with a sibling `users-guide.md`
symlink to the imported OrthoConfig user's guide. The root-level
`ortho-config-v0-10-0-migration-guide.md` and `v0-10-0-migration-guide.md`
files are compatibility entry points. They keep the imported user's guide's
relative migration links working without editing either upstream document. The
`adrs/adr-0004-cargo-external-subcommand-entry-point.md` (a symlink to the
renumbered `adrs/adr-0018-cargo-external-subcommand-entry-point.md`),
`v0-9-0-migration-guide.md`, and sibling `../ortho_l10n/README.md` paths are
repository-owned pointers to their upstream v0.10.0 sources. A
`docs/ortho_l10n/README.md` symlink resolves the migration guide's unchanged
relative link to the top-level compatibility README.

Code review identified minor grammar issues in the upstream migration guide.
They remain unchanged to preserve the required source bytes.

Keep the imported files unchanged; revise this record only if their source
provenance changes.
