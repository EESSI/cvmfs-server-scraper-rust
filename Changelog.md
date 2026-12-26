# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html)
starting with version 0.1.0. While the crate is pre-1.0, breaking API changes
increment the minor version; compatible changes increment the patch version.

## [Unreleased]

## [0.2.1] - 2026-12-26

### Added

- Added `ServerReport::combined_metadata()` for the legacy ten-field status page layout and `public_metadata()` for selective disclosure. The latter withholds administrator, email and custom data by default. Existing metadata accessors and serialization remain unchanged.
- Added `RepositorySelection::explicit_repositories()` for monitoring the configured set after exclusions, independent of discovery.
- Added `published_at_seconds()` on manifests and scraped repositories to distinguish absence, epoch zero and out-of-range values without a date-library dependency in callers. Repositories now also expose `catalog_size()` and `ttl()` directly.
- Added `Scraper::scrape_with_server_timeout()` to vary the per-server budget between runs while sharing the validated plan, connections and request limits.

### Changed

- Updated the locked `proc-macro2` dependency to 1.0.109.

## [0.2.0] - 2026-12-26

### Security

- Required `serde_json` 1.0.157 or newer for [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html), [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html) and [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html).
- Required `url` 2.5.9 or newer for [RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html). Both dependency minimums apply to downstream applications as well as this repository.
- Pinned external GitHub Actions to release commits and disabled credential persistence on every checkout.

### Breaking changes

- Replaced unmaintained Chrono ([RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html)) with Jiff. Date conversions now return `cvmfs_server_scraper::Timestamp`. Use `as_second()` for Unix seconds. The wire representations of server dates and manifest timestamps are unchanged.
- Rejected address fields set to `null`, ambiguous URL forms that normalize to a different origin or hide paths, and signed GeoAPI positions. See the [0.1.x migration guide](README.md#migrating-from-01x).

### Added

- Added `ScrapedServer::into_result()` to retain the original `FailedServer` and its error chain. Check `repository_outcome()` separately for partial, failed or empty collections.
- Added `ScrapeOptions::redirects()`, public error documentation and automated checks for undocumented or unreachable public APIs. The default test suite now compiles the README examples.

### Fixed

- Kept ambiguous time zones as text. Recognized numeric offsets and UTC/GMT dates produce UTC instants, including GNU dates with space-padded days.
- Applied the GeoAPI 16 KiB hard limit while downloading, even with a larger configured response limit.
- Removed redundant copies from discovery, single-server validation, serialization and URL handling. Successful repository lookups now use binary search.

### Deprecated

- Use `Option<ReportedTimestamp>` for optional dates and `as_str()` for borrowed text.
- Replace `into_report()` with `into_result()`, and `get_failed_server()` with `into_failed_server()`.
- Replace `map_response_order_to_geoapi_hostnames()` with `ordering().ordered_hosts()` and `output()` with application-controlled debug formatting.

### Changed

- Updated the lockfile, narrowed the futures dependency to `futures-util`, and upgraded Tokio to 1.55.0, `rstest` to 0.29.1, `cargo-audit` to 0.23.0 and `cargo-llvm-cov` to 0.9.4. Rust 1.88 remains supported.
- Updated the disposable integration testbed to [CVMFS 2.14.2](https://github.com/cvmfs/cvmfs/releases/tag/cvmfs-2.14.2).

## [0.1.1] - 2026-11-05

### Security

- Updated locked `rustls` to 0.23.46, resolving [RUSTSEC-2026-0346](https://rustsec.org/advisories/RUSTSEC-2026-0346.html), [RUSTSEC-2026-0347](https://rustsec.org/advisories/RUSTSEC-2026-0347.html), [RUSTSEC-2026-0348](https://rustsec.org/advisories/RUSTSEC-2026-0348.html), and [RUSTSEC-2026-0349](https://rustsec.org/advisories/RUSTSEC-2026-0349.html).
- Updated locked `rustls-webpki` to 0.103.16 and `webpki-root-certs` to 1.0.11 to reject distrusted emSign intermediates ([RUSTSEC-2026-0382](https://rustsec.org/advisories/RUSTSEC-2026-0382.html), [RUSTSEC-2026-0383](https://rustsec.org/advisories/RUSTSEC-2026-0383.html); CVE-2026-111943).
- Raised the Tokio dependency minimum to 1.54.1, resolving the `AsyncFd` I/O safety advisory [RUSTSEC-2026-0386](https://rustsec.org/advisories/RUSTSEC-2026-0386.html).
- Consumers with an existing lockfile should also update `rustls`, `rustls-webpki`, and `webpki-root-certs`; a library's lockfile does not constrain downstream resolution. Advisory applicability depends on enabled features and API usage.

### Changed

- Refreshed all Rust dependencies to their latest compatible releases and upgraded the `rstest` development dependency to 0.28.0. Rust 1.88 remains supported.
- Updated artifact uploads to `actions/upload-artifact` v7.0.2 and crates.io authentication to `rust-lang/crates-io-auth-action` v1.0.6.

## [0.1.0] - 2026-09-29

### Fixed

- Reject malformed manifests without panicking, validate one-based GeoAPI permutations, and enforce hostname/repository validation during deserialization.
- Bound request duration, streamed body size, discovery count, and concurrency; disable redirects by default and offer bounded same-origin redirects.
- Correct forced-only selection and validate effective S3 selections before network work. Autodetection falls back only on index HTTP 404 and reports that assumption explicitly.
- Support optional manifest fields, supported digest algorithms, unsigned protocol ranges, owned JSON deserialization, identity binding, and exact binary signature preservation.
- Preserve unsupported timestamp text without assigning an incorrect UTC instant. Preserve optional contact/GeoAPI failure details without discarding repository results.
- Preserve completed repositories and probes at the server deadline, report unfinished repositories by name, and isolate manifest/status failures to their repository.
- Accept legacy server JSON `hostname` values as HTTP origins; reject configurations supplying both `hostname` and `endpoint`.

### Breaking changes

- Introduced validated `ServerEndpoint`, `RepositoryName`, manifest scalar/hash types, `RepositorySelection`, immutable `ValidatedScrapePlan`, `RepositoryManifest`, and `GeoapiOrdering`.
- Populated objects now expose read-only accessors. Server construction takes an explicit HTTP(S) origin, and single-server scraping takes `ScrapeOptions`.
- Backend resolution and optional probe outcomes use dedicated enums. See the README migration table for API and serialization changes.
- Replaced `ScrapedServer::Populated` / `PopulatedServer` with `Collected(Box<ServerReport>)`. Reports preserve successful repositories and named `failed_repositories()`, even when every repository failed. Configuration and discovery failures still produce `FailedServer`.
- Removed `ScrapedServer::is_ok()`, `is_failed()`, and `is_populated()`. Match the result enum and inspect `ServerReport::repository_outcome()`: `Complete`, `Partial`, `AllFailed`, or `Empty`. `Complete` requires at least one repository and no repository failures; optional-probe outcomes remain independent. Replace populated-server accessors with `as_report()` or `into_report()`.
- Replaced default production-network tests with deterministic loopback regressions; public smoke tests are opt-in.
- Narrowed runtime dependency features, moved test dependencies to dev-dependencies, and added CI linting, caching, bounded jobs and advisory checks.

### Changed

- Restored crate and API documentation for the validated types, including manifest fields, builder transitions, server roles, and optional metadata semantics.
- Documented hostname identity versus transport endpoints, canonical configuration serialization, checked revision/timestamp conversions, and consumer handling of partial results.
- Added an `online-tests` PR label to enable public EESSI checks covering discovery, metadata, repository selection, GeoAPI, S3 backends, mixed-server scraping, and repeated cycles using the same validated scraper.
- Replaced `yare` with `rstest` named cases, expanded domain and loopback regression coverage, and added downloadable CI coverage reports.
- Updated all Rust dependencies to their latest compatible releases.
- Raised the minimum supported Rust version to 1.88 for the updated dependencies.
- Updated GitHub Actions checkout to v7.0.1 and added tests of the locked dependencies on Rust 1.88 and stable.
- Updated the crate's repository and homepage links to the EESSI organization.

## [0.0.7] - 2026-06-08

### Changed

- Updated dependencies, including moving to the current `reqwest` 0.13 and `rand` 0.10 lines.
- Set the minimum supported Rust version to 1.85.
- `ScrapedServer::Populated` now stores `PopulatedServer` behind a `Box` to reduce enum size. Consumers that directly pattern match on this variant may need to dereference or unbox the value.
- Added `ScrapedServer` helper methods: `is_populated`, `as_populated_server`, `as_failed_server`, `into_populated_server`, and `into_failed_server`.
- Removed the inherent `Hostname::to_string` method; use the standard `ToString` implementation from `Display` instead.

## [0.0.6] - 2025-10-20

### Added

- `scrape` for a server now takes a boolean argument to indicate if only the explicitly listed repositories for that server are to be scraped, overriding `ignored_repositories`.
  This parameter is also added to the `scrape_servers` API, in both cases requiring consumers to update their code accordingly. To retain previous behavior, pass `false` to
  either function. If using the builder interface, `only_scrape_forced_repositories(true|false)` is available. The default is `false`, retaining previous behavior and requiring no changes.

## [0.0.5] - 2024-10-18

### Added

- ServerMetadata is now serializable.

## [0.0.4] - 2024-09-16

### Fixed

- Do not try to scrape GeoAPI information from stratum0.

## [0.0.3] - 2024-09-16

### Added

- Made last_gc and last_snapshot in .cvmfs_status.json properly optional.
- GeoAPI support.
- A builder interface for scraping, `Scraper`, allowing for easier configuration of the scraper and more flexibility in the future.
- Pre-flight validation of the scraper configuration when using the builder interface.
- Support for ignoring repositories to prevent them from being part of the scan. Note that ignoring takes precedence over even explicit including.
- A changelog...

### Changed

- Updated dependencies.
- The `server_scraper` function now takes a fourth argument, an optional list of GeoAPI servers to test against.

## [0.0.2] - 2024-06-30

### Added

- Improved documentation for relevant types.
- Re-exported MaybeRfc2822DateTime and Manifest.

### Changed

- Moved from using a from_str-like interface to create Manifests to implementing FromStr and thus allowing the use of parse().

## [0.0.1] - 2024-06-30

### Added

- Initial release.
