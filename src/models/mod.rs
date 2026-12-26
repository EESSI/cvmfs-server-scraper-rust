mod cvmfs_published;
pub(crate) mod cvmfs_status_json;
mod generic;
mod geoapi;
mod manifest_values;
mod meta_json;
pub(crate) mod repositories_json;
mod servers;

pub(crate) use cvmfs_published::MAX_MANIFEST_BYTES;
pub use cvmfs_published::{Manifest, RepositoryIdentity, RepositoryManifest, SignatureBytes};
#[expect(
    deprecated,
    reason = "expose the compatibility type through the crate root"
)]
pub use generic::MaybeRfc2822DateTime;
pub use generic::{HexString, Hostname, ReportedTimestamp, RepositoryName};
pub(crate) use geoapi::MAX_GEOAPI_BYTES;
pub use geoapi::{
    GeoapiHostId, GeoapiOrdering, GeoapiOutcome, GeoapiServerQuery, GeoapiSkipReason,
};
pub use manifest_values::{
    CatalogSize, CatalogTtl, ContentHash, HashAlgorithm, Revision, RootPathMd5, UnixTimestamp,
};
pub use meta_json::{ContactMetadata, MetadataView};
pub use servers::{
    BackendResolution, FailedRepository, FailedServer, OptionalFetch, PopulatedRepositoryOrReplica,
    RepositoryOutcome, ScrapedServer, Server, ServerBackendType, ServerMetadata, ServerReport,
    ServerType,
};
