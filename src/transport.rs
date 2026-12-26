use crate::{ConfigurationError, Hostname, RepositoryName, ScrapeError};
use reqwest::{redirect, Client};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{fmt, str::FromStr, sync::Arc, time::Duration};
use tokio::sync::Semaphore;
use url::{Host, Position, Url};

/// A validated HTTP(S) origin, including an optional port. Contains no credentials,
/// query, fragment, or base path. This is syntax validation, not egress authorization.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct ServerEndpoint(Url);
impl FromStr for ServerEndpoint {
    type Err = ConfigurationError;
    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let invalid = |reason: &str| ConfigurationError {
            field: "server endpoint",
            reason: reason.into(),
        };
        if input.trim() != input || input.bytes().any(|b| b.is_ascii_control()) {
            return Err(invalid("whitespace and control characters are not allowed"));
        }
        // Check the original authority before URL normalization erases empty
        // credentials, dot segments, extra slashes or an empty port.
        let (_, authority) = input
            .split_once("://")
            .filter(|(scheme, _)| {
                scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
            })
            .ok_or_else(|| invalid("expected an absolute http:// or https:// origin"))?;
        let authority = authority.strip_suffix('/').unwrap_or(authority);
        if authority.contains(['/', '\\', '@', '%', '?', '#']) || authority.ends_with(':') {
            return Err(invalid("expected a host and optional numeric port only"));
        }
        let url = Url::parse(input).map_err(|e| invalid(&e.to_string()))?;
        // URL parsing canonicalizes IDNA and IP addresses. Reject alternate
        // spellings of IPv4 hosts and apply our DNS label rules after IDNA.
        match url.host() {
            Some(Host::Domain(host)) => {
                host.parse::<Hostname>()
                    .map_err(|e| invalid(&e.to_string()))?;
            }
            Some(Host::Ipv4(_)) if authority.split(':').next() != url.host_str() => {
                return Err(invalid("use dotted decimal IPv4 addresses"));
            }
            Some(Host::Ipv4(_) | Host::Ipv6(_)) => {}
            None => return Err(invalid("expected a host")),
        }
        Ok(Self(url))
    }
}
impl Serialize for ServerEndpoint {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.0.as_str())
    }
}
impl TryFrom<String> for ServerEndpoint {
    type Error = ConfigurationError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}
impl From<ServerEndpoint> for String {
    fn from(value: ServerEndpoint) -> Self {
        value.0.to_string()
    }
}
impl fmt::Display for ServerEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl ServerEndpoint {
    /// Canonical origin, including its root slash.
    pub fn as_url(&self) -> &Url {
        &self.0
    }
    /// Host without scheme or port. IPv6 addresses include brackets.
    pub fn host(&self) -> &str {
        &self.0[Position::BeforeHost..Position::AfterHost]
    }
    pub(crate) fn index(&self) -> ResourceEndpoint {
        self.resource(
            &["cvmfs", "info", "v1", "repositories.json"],
            ResourceKind::Index,
        )
    }
    pub(crate) fn metadata(&self) -> ResourceEndpoint {
        self.resource(
            &["cvmfs", "info", "v1", "meta.json"],
            ResourceKind::Metadata,
        )
    }
    pub(crate) fn repository<'a>(&'a self, name: &'a RepositoryName) -> RepositoryEndpoint<'a> {
        RepositoryEndpoint { server: self, name }
    }
    fn resource(&self, segments: &[&str], kind: ResourceKind) -> ResourceEndpoint {
        let mut url = self.0.clone();
        url.path_segments_mut()
            .expect("validated HTTP origin is a base URL")
            .clear()
            .extend(segments);
        ResourceEndpoint { url, kind }
    }
}
pub(crate) struct RepositoryEndpoint<'a> {
    server: &'a ServerEndpoint,
    name: &'a RepositoryName,
}
impl RepositoryEndpoint<'_> {
    pub(crate) fn manifest(&self) -> ResourceEndpoint {
        self.server.resource(
            &["cvmfs", self.name.as_str(), ".cvmfspublished"],
            ResourceKind::Manifest,
        )
    }
    pub(crate) fn status(&self) -> ResourceEndpoint {
        self.server.resource(
            &["cvmfs", self.name.as_str(), ".cvmfs_status.json"],
            ResourceKind::Metadata,
        )
    }
    pub(crate) fn geoapi(&self, nonce: &str, hosts: &[Hostname]) -> ResourceEndpoint {
        let hosts = hosts
            .iter()
            .map(Hostname::as_str)
            .collect::<Vec<_>>()
            .join(",");
        self.server.resource(
            &[
                "cvmfs",
                self.name.as_str(),
                "api",
                "v1.0",
                "geo",
                nonce,
                &hosts,
            ],
            ResourceKind::Geoapi,
        )
    }
}
#[derive(Clone, Copy)]
enum ResourceKind {
    Index,
    Metadata,
    Manifest,
    Geoapi,
}
pub(crate) struct ResourceEndpoint {
    url: Url,
    kind: ResourceKind,
}
impl ResourceEndpoint {
    pub(crate) fn url(&self) -> &Url {
        &self.url
    }
}

macro_rules! bounded_limit {
    ($name:ident, $max:expr, $docs:literal) => {
        #[doc = $docs]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct $name(usize);
        impl $name {
            /// Check the configured limit.
            ///
            /// # Errors
            /// Returns an error for zero or a value above the documented maximum.
            pub fn new(value: usize) -> Result<Self, ConfigurationError> {
                if value == 0 || value > $max {
                    return Err(ConfigurationError {
                        field: stringify!($name),
                        reason: format!("expected 1..={}, got {value}", $max),
                    });
                }
                Ok(Self(value))
            }
            /// The validated limit.
            pub fn get(self) -> usize {
                self.0
            }
        }
    };
}
bounded_limit!(
    ResponseByteLimit,
    64 * 1024 * 1024,
    "Response budget of 1 byte through 64 MiB."
);
bounded_limit!(
    ConcurrencyLimit,
    1024,
    "At most 1 to 1024 concurrent operations."
);
bounded_limit!(
    RepositoryLimit,
    100_000,
    "Repository count limit between 1 and 100,000."
);

/// Positive timeout of at most one hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestTimeout(Duration);
impl RequestTimeout {
    /// Validate a timeout for a connection, read, request or server.
    ///
    /// # Errors
    /// Rejects zero and durations longer than an hour.
    pub fn new(value: Duration) -> Result<Self, ConfigurationError> {
        if value.is_zero() || value > Duration::from_secs(3600) {
            return Err(ConfigurationError {
                field: "RequestTimeout",
                reason: "expected a positive duration of at most one hour".into(),
            });
        }
        Ok(Self(value))
    }
    /// The validated duration.
    pub fn get(self) -> Duration {
        self.0
    }
}

/// Rules for following HTTP redirects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RedirectPolicy {
    /// Reject redirects, preserving the configured origin.
    #[default]
    None,
    /// At most five redirects within the exact original scheme/host/port.
    SameOrigin,
}

/// Bounded transport and scheduling settings. Changes require checked scalar types.
#[derive(Debug, Clone, Copy)]
#[must_use]
pub struct ScrapeLimits {
    connect_timeout: RequestTimeout,
    read_timeout: RequestTimeout,
    request_timeout: RequestTimeout,
    server_timeout: RequestTimeout,
    index_bytes: ResponseByteLimit,
    metadata_bytes: ResponseByteLimit,
    manifest_bytes: ResponseByteLimit,
    geoapi_bytes: ResponseByteLimit,
    servers: ConcurrencyLimit,
    repositories: ConcurrencyLimit,
    requests: ConcurrencyLimit,
    repository_count: RepositoryLimit,
}
impl Default for ScrapeLimits {
    fn default() -> Self {
        Self {
            connect_timeout: RequestTimeout(Duration::from_secs(5)),
            read_timeout: RequestTimeout(Duration::from_secs(10)),
            request_timeout: RequestTimeout(Duration::from_secs(30)),
            server_timeout: RequestTimeout(Duration::from_secs(300)),
            index_bytes: ResponseByteLimit(2 * 1024 * 1024),
            metadata_bytes: ResponseByteLimit(256 * 1024),
            manifest_bytes: ResponseByteLimit(crate::models::MAX_MANIFEST_BYTES),
            geoapi_bytes: ResponseByteLimit(crate::models::MAX_GEOAPI_BYTES),
            servers: ConcurrencyLimit(8),
            repositories: ConcurrencyLimit(4),
            requests: ConcurrencyLimit(32),
            repository_count: RepositoryLimit(10_000),
        }
    }
}
macro_rules! limit_methods {
    ($($name:ident, $with:ident, $ty:ty, $description:literal;)+) => { $(
        #[doc = concat!("Returns ", $description, ".")]
        pub fn $name(&self) -> $ty { self.$name }
        #[doc = concat!("Sets ", $description, ".")]
        pub fn $with(mut self, value: $ty) -> Self { self.$name = value; self }
    )+ };
}
impl ScrapeLimits {
    limit_methods! {
        connect_timeout, with_connect_timeout, RequestTimeout, "the connection timeout (default 5 s)";
        read_timeout, with_read_timeout, RequestTimeout, "the timeout per read (default 10 s)";
        request_timeout, with_request_timeout, RequestTimeout, "the deadline for a complete HTTP request (default 30 s)";
        server_timeout, with_server_timeout, RequestTimeout, "the deadline per admitted server (default 300 s)";
        index_bytes, with_index_bytes, ResponseByteLimit, "the index response limit (default 2 MiB)";
        metadata_bytes, with_metadata_bytes, ResponseByteLimit, "the contact and status response limit (default 256 KiB each)";
        manifest_bytes, with_manifest_bytes, ResponseByteLimit, "the manifest limit (default and hard maximum 1 MiB)";
        geoapi_bytes, with_geoapi_bytes, ResponseByteLimit, "the GeoAPI limit (default and hard maximum 16 KiB)";
        servers, with_servers, ConcurrencyLimit, "the number of simultaneous servers per run (default 8)";
        repositories, with_repositories, ConcurrencyLimit, "the number of simultaneous repositories per server (default 4)";
        requests, with_requests, ConcurrencyLimit, "the shared HTTP request budget across runs (default 32)";
        repository_count, with_repository_count, RepositoryLimit, "the maximum configured, discovered or selected repository count (default 10,000)";
    }
    fn byte_limit(&self, kind: ResourceKind) -> usize {
        match kind {
            ResourceKind::Index => self.index_bytes.get(),
            ResourceKind::Metadata => self.metadata_bytes.get(),
            ResourceKind::Manifest => self
                .manifest_bytes
                .get()
                .min(crate::models::MAX_MANIFEST_BYTES),
            ResourceKind::Geoapi => self.geoapi_bytes.get().min(crate::models::MAX_GEOAPI_BYTES),
        }
    }
}

/// Shared connection pool and global request budget. Kept private so callers
/// cannot inject a client that bypasses the validated transport policy.
#[derive(Debug)]
pub(crate) struct ScrapeClient {
    client: Client,
    limits: ScrapeLimits,
    permits: Semaphore,
}
impl ScrapeClient {
    pub(crate) fn new(
        limits: ScrapeLimits,
        redirects: RedirectPolicy,
    ) -> Result<Self, ScrapeError> {
        let policy = match redirects {
            RedirectPolicy::None => redirect::Policy::none(),
            RedirectPolicy::SameOrigin => redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 5 {
                    return attempt.error("redirect limit exceeded");
                }
                if attempt
                    .previous()
                    .first()
                    .is_some_and(|first| first.origin() != attempt.url().origin())
                {
                    attempt.error("redirect would leave the configured origin")
                } else {
                    attempt.follow()
                }
            }),
        };
        let client = Client::builder()
            // Bound retention of unused speculative connections. Native Apache
            // integration tests exposed stalled reuse after longer idle gaps.
            .pool_idle_timeout(Duration::from_secs(5))
            .connect_timeout(limits.connect_timeout.get())
            .read_timeout(limits.read_timeout.get())
            .timeout(limits.request_timeout.get())
            .redirect(policy)
            .user_agent(concat!(
                env!("CARGO_PKG_NAME"),
                "/",
                env!("CARGO_PKG_VERSION")
            ))
            .build()
            .map_err(|source| ScrapeError::Fetch {
                url: "HTTP client initialization".into(),
                source: Arc::new(source),
            })?;
        let permits = Semaphore::new(limits.requests.get());
        Ok(Self {
            client,
            limits,
            permits,
        })
    }
    pub(crate) async fn bytes(&self, endpoint: &ResourceEndpoint) -> Result<Vec<u8>, ScrapeError> {
        let url = &endpoint.url;
        let failure = |source| ScrapeError::Fetch {
            url: url.to_string(),
            source: Arc::new(source),
        };
        let _permit = self
            .permits
            .acquire()
            .await
            .expect("private semaphore is never closed");
        let mut response = self
            .client
            .get(endpoint.url.clone())
            .send()
            .await
            .map_err(failure)?;
        if !response.status().is_success() {
            return Err(ScrapeError::HttpStatus {
                url: url.to_string(),
                status: response.status().as_u16(),
            });
        }
        let limit = self.limits.byte_limit(endpoint.kind);
        let oversized = || ScrapeError::BodyTooLarge {
            url: url.to_string(),
            limit,
        };
        if response.content_length().is_some_and(|n| n > limit as u64) {
            return Err(oversized());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(failure)? {
            if chunk.len() > limit - body.len() {
                return Err(oversized());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
    pub(crate) async fn json<T: DeserializeOwned>(
        &self,
        endpoint: &ResourceEndpoint,
    ) -> Result<T, ScrapeError> {
        let bytes = self.bytes(endpoint).await?;
        serde_json::from_slice(&bytes).map_err(|source| ScrapeError::Json {
            url: endpoint.url.to_string(),
            source: Arc::new(source),
        })
    }
}
