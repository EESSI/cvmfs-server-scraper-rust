# CVMFS server scraper

This Rust library fetches CVMFS repository indexes, manifests, status files, server metadata, and GeoAPI responses. Domain values validate at input boundaries, HTTP work has explicit resource limits, and results distinguish backend assumptions and optional probe failures.

## Version 0.2.1 — 2026-12-26

Version 0.2.1 adds [status page integration](#status-page-integration) while preserving the 0.2.0 API and serialized data. It requires **Rust 1.88 or newer**. See the [release notes](https://github.com/EESSI/cvmfs-server-scraper-rust/releases/tag/v0.2.1) and [migration guide for 0.1.x](#migrating-from-01x). Upgrading from 0.0.7 also requires the [0.0.7 migration steps](#migrating-from-007).

While the crate is pre-1.0, breaking API changes increment the minor version and compatible changes increment the patch version.

## Installation

Add these dependencies to run the example with Tokio.

```toml
[dependencies]
cvmfs_server_scraper = "0.2.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

After updating an existing application's manifest, refresh its lockfile and check the dependency versions it actually uses.

```sh
cargo update -p cvmfs_server_scraper -p serde_json -p url
cargo audit
```

This release requires `serde_json` 1.0.157 and `url` 2.5.9 or newer. The [changelog](Changelog.md#020---2026-12-26) lists the corresponding RustSec advisories.

## Usage

A single scrape can return both successful repositories and individual repository failures. Use `into_result()?` to propagate a failure that prevented collection. Check the report separately for incomplete results.

```rust,no_run
use cvmfs_server_scraper::{ScrapeOptions, Server, ServerBackendType, ServerType};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let server = Server::new(
        ServerType::Stratum1,
        ServerBackendType::CVMFS,
        "http://azure-us-east-s1.eessi.science".parse()?,
    );
    let report = server.scrape(ScrapeOptions::default()).await.into_result()?;
    println!("{report}: {:?}", report.repository_outcome());
    for repo in report.repositories() {
        println!("{}: revision {}", repo.name(), repo.revision());
    }
    for failure in report.failed_repositories() {
        eprintln!("{}: {}", failure.name(), failure.error());
    }
    Ok(())
}
```

For repeated runs or multiple servers, build a reusable [`Scraper`](https://docs.rs/cvmfs_server_scraper/0.2.1/cvmfs_server_scraper/#example-scrape-several-servers). It shares connections and limits the total number of in-flight requests.

## Status page integration

Keep a validated scraper across collection cycles. `scrape_with_server_timeout(timeout)` accepts a checked `RequestTimeout` for one run while sharing the same connection pool and request budget. This changes the timeout for each admitted server. The original plan and other calls keep their own deadlines.

### Inputs to status rules

Use `scraper.plan().options().selection().explicit_repositories()` for the names expected before discovery, including when an index is unavailable. Apply that same set when calculating uptime and daily rollups. Discovery mode removes excluded names, and only mode uses the exact configured set. An empty set leaves no explicit expectations.

Keep the configured server inventory when a scrape fails. For each collected report, use `repositories()` for observed revisions and `failed_repositories()` for named failures. Check `repository_outcome()` before counting a server as available. An empty selection and a failed collection have different meanings. Compare revisions across servers using the same repository name.

The status application owns rule order, thresholds, replication grace and history retention. Keep those settings alongside the results if consumers need to explain a status. Publish only the intended configuration fields. The scraper has no access to application rules, storage paths or Grafana settings.

### Publishing server metadata

Both metadata views serialize a flat object with ten stable keys. Missing and withheld values are `null`. For JSON output add `serde_json = "1"` to your application.

| Field | `public_metadata()` | `combined_metadata()` |
| --- | --- | --- |
| `schema_version`, `cvmfs_version`, `last_geodb_update` | Index values including the original date text | Same |
| `os_id`, `os_version_id`, `os_pretty_name` | Included unless `without_os()` is set | Included |
| `organisation` | Included when supplied | Included when supplied |
| `administrator`, `email` | Opt in separately with `with_administrator()` and `with_email()` | Included |
| `custom` | Opt in to exact top-level scalar keys with `with_custom_keys(...)` | All custom JSON, including nested values |

```rust
use cvmfs_server_scraper::ServerReport;

fn page_metadata(report: &ServerReport) -> serde_json::Result<serde_json::Value> {
    let metadata = report.public_metadata().without_os().with_custom_keys(["site"]);
    serde_json::to_value(metadata)
}
```

Use `serde_json::to_value(report.combined_metadata())?` only when the consumer is meant to receive all contact information. This preserves the legacy status page layout without manually merging two JSON objects. Values come from the server. Review each field before publishing, escape text for HTML and inspect `report.contact()` for the distinction between a missing file and a failed request.

### Manifest observations

Use `repo.revision().get()`, `repo.catalog_size().get()`, `repo.ttl().get()` and `repo.published_at_seconds()` directly on each successful repository. The last method returns checked Unix seconds without requiring a date library in the adapter. Handle each repository separately so a bad timestamp cannot erase other observations.

```rust
use cvmfs_server_scraper::ServerReport;

fn publication_times(report: &ServerReport) {
    for repo in report.repositories() {
        match repo.published_at_seconds() {
            Ok(Some(seconds)) => println!("{} published at {seconds}", repo.name()),
            Ok(None) => println!("{} has no publication time", repo.name()),
            Err(error) => eprintln!("{} has an invalid timestamp: {error}", repo.name()),
        }
    }
}
```

## Repository selection and backends

`RepositorySelection::only(names)` scrapes exactly those validated names and has no exclusion list. `RepositorySelection::discover(include, exclude)` scrapes the union of discovered and included names, removing exclusions. Names are deduplicated and results are sorted by repository name. Empty effective lists are rejected for explicit S3 during preflight.

- `CVMFS` requires a valid schema-1 repository index consistent with the configured server role.
- `S3` skips index discovery and requires a nonempty effective repository selection.
- `AutoDetect` uses a valid index when available. Only an HTTP 404 permits an S3 fallback, reported as `BackendResolution::AssumedS3IndexNotFound`. This fallback requires a nonempty effective repository selection; each repository's result is then reported independently. DNS failures, timeouts, malformed indexes, authentication failures, and server errors remain errors.

Configuration and discovery/selection failures produce `ScrapedServer::Failed`. Once repository collection starts, `ScrapedServer::Collected(Box<ServerReport>)` retains a report, including when every repository fails. Each selected name appears exactly once in either `repositories()` or `failed_repositories()`, each sorted by name. A broken status file or manifest affects only its repository; other repositories continue.

Use `ServerReport::repository_outcome()` to inspect the selected repositories:

| `RepositoryOutcome` | Successful repositories | Failed repositories | Meaning |
| --- | --- | --- | --- |
| `Complete` | At least one | None | Every selected repository succeeded |
| `Partial` | At least one | At least one | Preserve successes and handle individual failures |
| `AllFailed` | None | At least one | Every selected repository failed; named errors remain available |
| `Empty` | None | None | No repositories were selected; repository availability was not tested |

Optional contact metadata has `Available`, `Absent` (404), and `Failed` outcomes. GeoAPI has `Available`, `Unsupported`, `Skipped`, and `Failed` outcomes, using the first successful repository in name order. Ancillary failures, including reaching the server deadline, preserve repository results and do not change `repository_outcome()`. A `Complete` repository outcome does not establish overall server health; inspect optional probes according to the consumer's policy.

GeoAPI uses one-based IDs. `GeoapiOrdering` validates a complete permutation against its immutable host list. Configure hosts with `GeoapiProbe::Enabled(GeoapiHosts::new(hosts)?)`, or use `GeoapiProbe::Disabled`. Empty lists never silently select default hosts. S3 and Stratum0 servers are not probed.

## Transport and limits

`ServerEndpoint` accepts an HTTP or HTTPS origin with an optional port, including IP addresses. Credentials, paths, query strings, and fragments are rejected. Repository URLs are assembled from validated path segments. `Hostname` stores lowercase ASCII names, including punycode; `RepositoryName` preserves case and permits only ASCII letters, digits, dots, underscores, and hyphens, with no empty dot components.

Redirects are disabled by default. `RedirectPolicy::SameOrigin` permits at most five redirects within the original scheme, host, and port. Cross-origin redirects and HTTPS downgrades are rejected. Choose an HTTPS endpoint when supported by the server. Hostname/endpoint syntax validation is not network authorization: applications accepting untrusted server configuration must enforce their own permitted destinations and network access policy.

A validated scraper reuses one HTTP client and global request budget across runs. Idle connections expire after five seconds, avoiding stale unused connections between scrape cycles. Defaults are:

| Setting | Default |
| --- | --- |
| Connect / read / total request timeout | 5 / 10 / 30 seconds |
| Total deadline per admitted server | 300 seconds |
| Concurrent servers / repository jobs per server / global requests | 8 / 4 / 32 |
| Repository-index / metadata-or-status / manifest / GeoAPI response limit | 2 MiB / 256 KiB / 1 MiB / 16 KiB |
| Repository count per server | 10,000 |

A repository job fetches its status and manifest concurrently. Server results retain configuration order; repository results retain name order. The per-server deadline covers discovery, queued request permits, repositories, and ancillary probes, starting when the server is admitted. Request permits cover receiving the entire body and are released on cancellation. Body limits apply to bytes actually received, including chunked responses; Content-Length is also checked early. Configured server count determines the number of bounded batches; there is no separate whole-run deadline.

At that deadline, completed repository and probe results are retained. Active and queued repositories receive named timeout failures; unfinished optional requests receive independent timeout outcomes. No new repository jobs or probes start after the deadline. A deadline during index discovery still produces a failed server because the effective repository selection is not yet known.

Collection continues after individual repository failures within those same limits. This can take longer than failing immediately. `scrape()` returns after all configured servers finish, so additional collection work can delay delivery of healthy servers' results too.

Customize settings through checked newtypes:

```rust
use cvmfs_server_scraper::*;
use std::time::Duration;

fn options() -> Result<ScrapeOptions, ConfigurationError> {
    let limits = ScrapeLimits::default()
        .with_request_timeout(RequestTimeout::new(Duration::from_secs(15))?)
        .with_requests(ConcurrencyLimit::new(16)?)
        .with_repository_count(RepositoryLimit::new(2_000)?);
    Ok(ScrapeOptions::default().with_limits(limits))
}
```

Timeouts must be positive and at most one hour; concurrency is 1–1024, response limits 1 byte–64 MiB, and repository limits 1–100,000. Manifest and GeoAPI responses also have hard limits of 1 MiB and 16 KiB respectively, enforced during download and parsing. A smaller configured limit is honored. Scraper configuration checks the effective selection and configured list sizes before any requests.

## Manifest and time semantics

`Manifest` represents parsed observations, not authenticated data. Its fields use `Revision`, `CatalogSize`, `CatalogTtl`, `UnixTimestamp`, `ContentHash`, `RootPathMd5`, and `RepositoryName`. Optional protocol fields remain optional. SHA-1, RIPEMD-160, and SHAKE-128 hashes are supported with exact lengths and algorithm suffixes. The parser returns errors for malformed/duplicate fields without panicking.

Use `Manifest::from_bytes` for network/file contents. `signature().as_bytes()` (after handling the Option) preserves the exact bytes after the separator, including the checksum line and binary signature. Signatures are not verified. No result type claims cryptographic verification or publisher authorization.

`Manifest::bind_to_repository` rejects a conflicting repository name. `RepositoryManifest` cannot be deserialized or constructed through public fields; its identity is `Matched` when N agrees, or `Unspecified` when the protocol-optional N field is absent. `ReportedTimestamp` retains original text and exposes a parsed UTC instant only for recognized, offset-aware formats. Unknown/localized zone names remain unparsed instead of being silently interpreted as UTC.

## Migrating from 0.1.x

The return type of `datetime()` and `try_into_datetime()` changes from Chrono's `DateTime<Utc>` to Jiff's `Timestamp`, re-exported as `cvmfs_server_scraper::Timestamp`. The existing `Option` and `Result` wrappers remain. Use `as_second()` for Unix seconds and `to_string()` for UTC text ending in `Z`. Manifest timestamps still serialize as unsigned seconds. `ReportedTimestamp` still serializes as the original server string, including when its zone cannot be resolved.

```rust
use cvmfs_server_scraper::{ReportedTimestamp, Timestamp};

let observed = ReportedTimestamp::new("Fri, 21 Jun 2024 17:40:02 +0200".into());
let instant: Timestamp = observed.try_into_datetime().unwrap();
assert_eq!(instant.to_string(), "2024-06-21T15:40:02Z");
assert_eq!(instant.as_second(), 1_718_984_402);
```

The following compatibility helpers are deprecated in 0.2.0.

| Previous API | Recommended replacement |
| --- | --- |
| `MaybeRfc2822DateTime` | `Option<ReportedTimestamp>` distinguishes missing data from present, unparsed text |
| `ScrapedServer::into_report()` | `into_result()` returns the original `FailedServer` on error, including the endpoint and typed cause |
| `get_failed_server()` | `as_failed_server()` borrows a failure and `into_failed_server()` takes ownership |
| `query.map_response_order_to_geoapi_hostnames()` | `query.ordering().ordered_hosts()` yields borrowed hosts. Use `.cloned().collect::<Vec<_>>()` for an owned list |
| `to_str()` on hostnames, repository names or hex strings | `as_str()` |
| `output()` | Format with `{value:#?}` through the application's own logger or output stream |

Supply one non-null address field in server JSON. Omit unused fields entirely. Use a literal HTTP(S) origin with a canonical host and optional port. Empty credentials, empty ports, escaped hosts, normalized paths and abbreviated IPv4 addresses are rejected. GeoAPI IDs must use unsigned decimal digits without a leading plus sign.

## Migrating from 0.0.7

Version 0.1.0 introduces the following breaking API changes from 0.0.7:

| Previously | Now |
| --- | --- |
| `Server::new(..., Hostname)` / JSON `hostname` | Constructor takes `ServerEndpoint`; JSON accepts legacy `hostname` or an explicit HTTP(S) `endpoint` and serializes as `endpoint` |
| Forced/ignored lists plus `only_scrape_forced_repositories(bool)` | `RepositorySelection::only(...)` or `::discover(include, exclude)`, containing `RepositoryName` values |
| `Server::scrape(repos, ignored, only, geoapi)` | `Server::scrape(ScrapeOptions)`; shares builder validation |
| `geoapi_servers(...)` | `geoapi(GeoapiProbe::Enabled(GeoapiHosts::new(hosts)?))` |
| Public populated-server/repository fields | Read-only accessor methods |
| `ScrapedServer::Populated(Box<PopulatedServer>)` | `ScrapedServer::Collected(Box<ServerReport>)`; a report may contain partial results or no successful repositories |
| `is_ok()`, `is_failed()`, `is_populated()` | Removed; match `ScrapedServer`, then inspect `ServerReport::repository_outcome()` and optional probes |
| `as_populated_server()`, `into_populated_server()`, `get_populated_server()` | `as_report()` or `into_result()` retrieves a report regardless of its outcomes |
| `backend_detected: ServerBackendType` | `backend(): BackendResolution`, including an explicit assumption state |
| `metadata.administrator` and other contact fields | `contact(): OptionalFetch<ContactMetadata>` |
| `manifest.s`, `.d`, `.b`, `.n` | `revision()`, `ttl()`, `catalog_size()`, `repository_name()` with typed values |
| Signed revision integers | `Revision::get(): u64` |
| Required `manifest.t: i64` | `published_at(): Option<UnixTimestamp>`; `datetime()` checks representability |
| One repository failure fails the entire server | Successful repositories and named `failed_repositories()` coexist; require `RepositoryOutcome::Complete` for a nonempty selection with no repository failures |
| Required history/metadata/reflog hashes | Optional, validated `ContentHash` values |
| Text signature | `Option<SignatureBytes>`; serialized as bytes, preserving binary data |
| Zero-based GeoAPI fixtures / directly mutable query vectors | One-based `GeoapiHostId` values in a validated `GeoapiOrdering` |
| `Option<MaybeRfc2822DateTime>` in scraped models | `Option<ReportedTimestamp>` |

Error enums now retain endpoint context and underlying causes, so consumers matching error variants must update those matches. Serialized repository results nest the requested name, parsed manifest, and identity outcome inside `RepositoryManifest`; consumers of the old repository JSON layout must update their readers.

The result names and generic predicates are changed deliberately so existing callers must choose how to handle partial, failed, and empty collections. Both `Collected` and an `Ok` from `into_result()` indicate that a report exists. Check its repository outcome before assuming any fetch succeeded. `as_failed_server()` and `into_failed_server()` remain available only for failures before repository collection; an `AllFailed` report is still `Collected` and retains every repository error. Do not treat `as_failed_server().is_none()` as a health check.

### Configuration and identity

Existing server JSON such as `{"server_type":"Stratum1","hostname":"example.org"}` still deserializes, using `http://example.org/` and the default `AutoDetect` backend. Explicit `backend_type` values remain supported. New configurations may instead specify `"endpoint":"https://example.org:8443"`. Supply exactly one address; configurations with both are rejected. Both forms undergo validation, so invalid legacy hostnames are not grandfathered in. Serialization writes the canonical `endpoint` form; reading old configurations is supported, but writing them back changes their shape.

Applications with a public configuration format should own that format and convert it into scraper types at their network boundary. Keep the application's server identity separate from its transport endpoint. `Server::hostname()` excludes scheme and port, so HTTP and HTTPS endpoints or different ports on the same host share that value. A consumer keyed by hostname must reject those collisions or introduce an explicit stable identity before supporting multiple endpoints per host. Existing hostname history keys should not silently become full URLs. Endpoint hosts can also be IP addresses, which a consumer's hostname type may not support.

### Revisions and timestamps

`Revision` uses `u64` because revisions are non-negative, including zero, and CVMFS stores them as `uint64_t`; see the [CVMFS manifest definition](https://github.com/cvmfs/cvmfs/blob/devel/cvmfs/manifest.h). The previous `i32` representation restricted valid revisions to 2,147,483,647. Consumers should migrate revision observations, replication tracking, and persisted history together to an unsigned revision type. Until then, use `i32::try_from(revision.get())` and report out-of-range observations explicitly. Do not use truncating casts.

The manifest's publication timestamp `T` is optional in the [CVMFS parser](https://github.com/cvmfs/cvmfs/blob/devel/cvmfs/manifest.cc). Absence is `None`; an explicitly supplied zero remains zero. A present `UnixTimestamp` can also exceed the datetime library's range: call `datetime()` to validate it. For a consumer that still requires an `i32` revision and a valid timestamp, a checked adapter can use:

```rust
use cvmfs_server_scraper::Manifest;

fn legacy_observation(manifest: &Manifest) -> Result<(i32, i64), Box<dyn std::error::Error>> {
    let revision = i32::try_from(manifest.revision().get())?;
    let timestamp = manifest.published_at_seconds()?.ok_or("publication timestamp is missing")?;
    Ok((revision, timestamp))
}
```

Treat conversion errors as unavailable facts for the affected repository and preserve other observations. A domain that can represent missing publication time may still compare revisions, while reporting time-dependent checks as unknown. Never substitute zero or scrape time for a missing publication timestamp. Scrape time and publication time describe different events.

Consumers must also preserve partial results at their own boundary: collecting conversions into a single `Result<Vec<_>, _>` recreates the all-or-nothing behavior. Pass the intended deadline through `ScrapeLimits`; an outer timeout that cancels the whole scrape first cannot recover its completed results.

### Other compatibility types

The deprecated `MaybeRfc2822DateTime` wrapper remains available for compatibility. `HexString` remains available for general hex data, but manifests use algorithm-aware digest types. JSON deserialization routes through validating constructors, including owned values and escaped strings. Scrape plans, bound repository results, and query results intentionally do not implement Deserialize. Deserializing a GeoapiOrdering reruns its relationship validation.

## Development

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --all -- --check
```

Default tests use local loopback fixtures and require permission to bind `127.0.0.1`. They do not contact production servers. A separate CI job runs 17 integration cases against a disposable [CVMFS testbed](https://github.com/terjekv/cvmfs-testbed) on every PR, covering real S0/S1/S3 data, publication, replication lag, outages, and recovery. See [testing and coverage](docs/testing.md) for local testbed setup.

Add the `online-tests` label to a PR to enable the separate online CI workflow, or run `cargo test --locked --test online -- --ignored --test-threads=1` locally. The ten online cases exercise the public EESSI Stratum1 and S3 deployments. Rust 1.88 is the minimum supported version; CI checks it and stable.

Parameterized tests use `rstest` with named `#[case::name(...)]` cases. See [testing and coverage](docs/testing.md) for coverage commands, the measured baseline, remaining gaps, and CI reports.

## Releasing

Version tags (`v<VERSION>`) publish to crates.io through GitHub Actions trusted publishing. See [the release guide](docs/releasing.md) for one-time maintainer setup, release preparation, and handling existing tags.

## License

MIT; see [LICENSE.txt](LICENSE.txt).
