use crate::{OptionalFetch, ReportedTimestamp, ServerReport};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fmt};

/// Optional server-supplied contact metadata, without a validation/trust claim.
/// Read from `cvmfs/info/v1/meta.json`; availability and fetch errors are represented
/// separately by [`crate::OptionalFetch`] on [`crate::ServerReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContactMetadata {
    /// Administrator name or team, as reported by the server.
    pub administrator: Option<String>,
    /// Contact email text; no deliverability or address validation is performed.
    pub email: Option<String>,
    /// Organisation responsible for the server.
    pub organisation: Option<String>,
    /// Administrator-defined JSON with no fixed schema.
    pub custom: Option<Value>,
}

/// A borrowed, flat, serializable view of the index and contact metadata.
///
/// Start with [`ServerReport::public_metadata`] to opt in to individual contact
/// fields. Withheld or unavailable values serialize as `null` to keep a stable
/// shape. Use [`ServerReport::contact`] to distinguish a missing file from an error.
#[derive(Serialize)]
#[must_use]
pub struct MetadataView<'a> {
    // Only the explicitly named fields below may cross the publication boundary.
    #[serde(skip)]
    contact: Option<&'a ContactMetadata>,
    schema_version: Option<u32>,
    cvmfs_version: Option<&'a semver::Version>,
    last_geodb_update: Option<&'a ReportedTimestamp>,
    os_version_id: Option<&'a str>,
    os_pretty_name: Option<&'a str>,
    os_id: Option<&'a str>,
    administrator: Option<&'a str>,
    email: Option<&'a str>,
    organisation: Option<&'a str>,
    custom: Option<CustomFields<'a>>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum CustomFields<'a> {
    All(&'a Value),
    Selected(BTreeMap<&'a str, &'a Value>),
}

impl fmt::Debug for MetadataView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never log the backing contact record or its arbitrary custom values.
        f.debug_struct("MetadataView")
            .field("schema_version", &self.schema_version)
            .field("cvmfs_version", &self.cvmfs_version)
            .finish_non_exhaustive()
    }
}

impl ServerReport {
    /// Borrow the six index fields and organisation for a public status page.
    ///
    /// Administrator, email and custom metadata are withheld by default. Fields
    /// come from the remote server and must still be escaped for display.
    /// Call [`MetadataView::without_os`] to hide operating system details.
    pub fn public_metadata(&self) -> MetadataView<'_> {
        let index = self.metadata();
        let contact = match self.contact() {
            OptionalFetch::Available(contact) => Some(contact),
            OptionalFetch::Absent | OptionalFetch::Failed(_) => None,
        };
        MetadataView {
            contact,
            schema_version: index.schema_version(),
            cvmfs_version: index.cvmfs_version(),
            last_geodb_update: index.last_geodb_update(),
            os_version_id: index.os_version_id(),
            os_pretty_name: index.os_pretty_name(),
            os_id: index.os_id(),
            administrator: None,
            email: None,
            organisation: contact.and_then(|c| c.organisation.as_deref()),
            custom: None,
        }
    }

    /// Borrow all ten fields in the legacy combined server metadata format.
    ///
    /// This includes contact addresses and **all** custom JSON, including nested
    /// values. Use [`Self::public_metadata`] for selective disclosure.
    pub fn combined_metadata(&self) -> MetadataView<'_> {
        let mut view = self.public_metadata().with_administrator().with_email();
        view.custom = view
            .contact
            .and_then(|c| c.custom.as_ref())
            .map(CustomFields::All);
        view
    }
}

impl MetadataView<'_> {
    /// Withhold the OS identifier, version and display name.
    pub fn without_os(mut self) -> Self {
        self.os_id = None;
        self.os_version_id = None;
        self.os_pretty_name = None;
        self
    }

    /// Include the server-supplied administrator name, if present.
    pub fn with_administrator(mut self) -> Self {
        self.administrator = self.contact.and_then(|c| c.administrator.as_deref());
        self
    }

    /// Include the server-supplied email address, if present.
    pub fn with_email(mut self) -> Self {
        self.email = self.contact.and_then(|c| c.email.as_deref());
        self
    }

    /// Replace the custom selection with exact, case-sensitive top-level keys.
    ///
    /// Only string, number, boolean and null values can be selected. Objects
    /// and arrays are never forwarded. No matches serialize as `custom: null`.
    /// Keys have no wildcard or path syntax.
    pub fn with_custom_keys(mut self, keys: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.custom = self.contact.and_then(|contact| {
            let object = contact.custom.as_ref()?.as_object()?;
            let mut selected = BTreeMap::new();
            for key in keys {
                if let Some((name, value)) = object.get_key_value(key.as_ref()) {
                    if !value.is_array() && !value.is_object() {
                        selected.insert(name.as_str(), value);
                    }
                }
            }
            (!selected.is_empty()).then_some(CustomFields::Selected(selected))
        });
        self
    }
}
