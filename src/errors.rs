use std::sync::Arc;
use thiserror::Error;

/// A manifest could not be decoded or bound to the requested repository.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    /// A required field is absent. The character identifies its key.
    #[error("Missing manifest field {0}")]
    MissingField(char),
    /// A field could not be decoded. Includes the key and the reason.
    #[error("Invalid manifest field {0}: {1}")]
    ParseError(char, String),
    /// A malformed line in the text section of the manifest.
    #[error("Invalid manifest line {line}: {reason}")]
    InvalidLine {
        /// One-based line number.
        line: usize,
        /// Reason the line was rejected.
        reason: String,
    },
    /// A field key appeared more than once.
    #[error("Duplicate manifest field {0}")]
    DuplicateField(char),
    /// The value contains invalid hexadecimal text.
    #[error("Invalid hex string: {0}")]
    InvalidHex(String),
    /// The digest has an invalid length, algorithm or encoding.
    #[error("Invalid digest: {0}")]
    InvalidDigest(String),
    /// The manifest exceeded the given byte limit.
    #[error("Manifest exceeds {0} bytes")]
    TooLarge(usize),
    /// The manifest explicitly names a different repository.
    #[error("Repository identity mismatch: requested {expected}, manifest names {actual}")]
    RepositoryMismatch {
        /// Requested repository name.
        expected: String,
        /// Name declared by the manifest.
        actual: String,
    },
}

/// A DNS hostname failed syntax validation.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum HostnameError {
    /// The hostname has an invalid byte length.
    #[error("Hostname is {0} bytes; expected 1..=253 ASCII bytes")]
    InvalidLength(usize),
    /// The enclosed DNS label is empty, too long or malformed.
    #[error("Invalid hostname label {0:?}: expected 1..=63 ASCII letters, digits or hyphens, starting and ending with a letter or digit; use punycode for international names")]
    InvalidLabel(String),
}

/// A repository name cannot be used as a single CVMFS path segment.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
#[error("Invalid repository name {value:?}: {reason}")]
pub struct RepositoryNameError {
    /// Rejected input.
    pub value: String,
    /// Validation rule that failed.
    pub reason: &'static str,
}

/// A configuration value or combination of options is invalid.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
#[error("Invalid {field}: {reason}")]
pub struct ConfigurationError {
    /// Name of the affected option.
    pub field: &'static str,
    /// Explanation of the invalid configuration.
    pub reason: String,
}

/// A request, discovery step or optional probe failed.
#[derive(Error, Debug, Clone)]
pub enum ScrapeError {
    /// The HTTP client could not complete the request or read its body.
    #[error("Request failed for {url}: {source}")]
    Fetch {
        /// URL of the requested resource.
        url: String,
        /// Underlying error.
        #[source]
        source: Arc<reqwest::Error>,
    },
    /// The response had a non-success HTTP status.
    #[error("HTTP {status} from {url}")]
    HttpStatus {
        /// URL of the requested resource.
        url: String,
        /// HTTP response status code.
        status: u16,
    },
    /// The response body could not be deserialized.
    #[error("Invalid JSON from {url}: {source}")]
    Json {
        /// URL of the requested resource.
        url: String,
        /// Underlying error.
        #[source]
        source: Arc<serde_json::Error>,
    },
    /// The declared or received body exceeds the effective byte limit.
    #[error("Response from {url} exceeds {limit} bytes")]
    BodyTooLarge {
        /// URL of the requested resource.
        url: String,
        /// Maximum permitted value.
        limit: usize,
    },
    /// The server deadline expired. The string identifies the unfinished work.
    #[error("Server scrape deadline exceeded for {0}")]
    Timeout(String),
    /// Discovery or selection exceeded the configured repository limit.
    #[error("Repository count {actual} exceeds configured limit {limit}")]
    RepositoryLimit {
        /// Number of repositories observed.
        actual: usize,
        /// Maximum permitted value.
        limit: usize,
    },
    /// No repositories were selected for the specified S3 endpoint.
    #[error("Empty effective repository list for S3 backend: {0}")]
    EmptyRepositoryList(String),
    /// Discovery is inconsistent with the configured server role.
    #[error("Server type mismatch: {0}")]
    ServerTypeMismatch(String),
    /// The index declares an unsupported schema version.
    #[error("Unsupported repository index schema {0}; supported schema is 1")]
    UnsupportedSchema(u32),
    /// A server value could not be converted to the expected type.
    #[error("Conversion error: {0}")]
    ConversionError(String),
    /// The GeoAPI response is malformed or inconsistent with the query.
    #[error("GeoAPI failure: {0}")]
    GeoAPIFailure(String),
    /// The scrape configuration failed validation.
    #[error(transparent)]
    Configuration(#[from] ConfigurationError),
}

impl ScrapeError {
    /// Whether the request returned HTTP 404. Only this status permits S3 fallback during discovery.
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::HttpStatus { status: 404, .. })
    }
}

/// An operation required a different kind of value.
#[derive(Error, Debug, Clone)]
pub enum GenericError {
    /// The requested conversion is unavailable for this value.
    #[error("Type error: {0}")]
    TypeError(String),
}

/// The underlying cause of a server or repository failure.
#[derive(Error, Debug, Clone)]
pub enum CVMFSScraperError {
    /// A transport, discovery or probe error.
    #[error(transparent)]
    Scrape(#[from] ScrapeError),
    /// The repository manifest failed parsing or identity validation.
    #[error("Manifest at {url}: {source}")]
    Manifest {
        /// URL of the requested resource.
        url: String,
        /// Underlying error.
        #[source]
        source: ManifestError,
    },
    /// A hostname failed validation.
    #[error(transparent)]
    Hostname(#[from] HostnameError),
    /// A repository name failed validation.
    #[error(transparent)]
    RepositoryName(#[from] RepositoryNameError),
    /// The scrape configuration failed validation.
    #[error(transparent)]
    Configuration(#[from] ConfigurationError),
    /// An operation failed to convert a value.
    #[error(transparent)]
    Generic(#[from] GenericError),
}
