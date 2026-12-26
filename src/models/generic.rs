use jiff::{fmt::rfc2822, Timestamp};
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

use crate::errors::{HostnameError, ManifestError, RepositoryNameError, ScrapeError};

/// Canonical lowercase ASCII DNS name. International names must use IDNA punycode.
/// Syntax validation does not authorize a network destination.
///
/// Names must contain 1..=253 bytes. Each dot-separated label contains 1..=63
/// ASCII letters, digits, or hyphens and starts and ends with a letter or digit.
/// Parsing, `TryFrom`, and serde all apply these rules and normalize case.
/// Ports, URL syntax, and trailing dots are rejected; use [`crate::ServerEndpoint`]
/// when configuring an HTTP(S) origin with a port.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(try_from = "String")]
pub struct Hostname(String);

impl TryFrom<String> for Hostname {
    type Error = HostnameError;
    fn try_from(mut s: String) -> Result<Self, Self::Error> {
        if s.is_empty() || s.len() > 253 {
            return Err(HostnameError::InvalidLength(s.len()));
        }
        for label in s.split('.') {
            if label.is_empty()
                || label.len() > 63
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                || !label.as_bytes()[0].is_ascii_alphanumeric()
                || !label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
            {
                return Err(HostnameError::InvalidLabel(label.into()));
            }
        }
        s.make_ascii_lowercase();
        Ok(Self(s))
    }
}

/// CVMFS repository identifier, never a URL or a path.
///
/// Accepts 1..=255 ASCII bytes consisting of letters, digits, dots, underscores,
/// and hyphens, with no empty dot-separated components. Case is preserved.
/// The same checks apply through parsing, `TryFrom`, and serde.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(try_from = "String")]
pub struct RepositoryName(String);
impl TryFrom<String> for RepositoryName {
    type Error = RepositoryNameError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        let reason = if s.is_empty() || s.len() > 255 {
            Some("expected 1..=255 bytes")
        } else if !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            Some("only ASCII letters, digits, '.', '_' and '-' are allowed; paths, escapes and queries are forbidden")
        } else if s.split('.').any(str::is_empty) {
            Some("dot-separated components must not be empty")
        } else {
            None
        };
        if let Some(reason) = reason {
            return Err(RepositoryNameError { value: s, reason });
        }
        Ok(Self(s))
    }
}

macro_rules! string_accessors {
    ($ty:ident, $error:ty) => {
        impl $ty {
            /// Borrow the validated text without allocating.
            pub fn as_str(&self) -> &str {
                &self.0
            }
            /// Compatibility alias for [`Self::as_str`].
            #[deprecated(since = "0.2.0", note = "use as_str() for borrowed text")]
            pub fn to_str(&self) -> &str {
                self.as_str()
            }
        }
        impl FromStr for $ty {
            type Err = $error;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                s.to_owned().try_into()
            }
        }
        impl TryFrom<&str> for $ty {
            type Error = $error;
            fn try_from(s: &str) -> Result<Self, Self::Error> {
                s.parse()
            }
        }
        impl From<$ty> for String {
            fn from(value: $ty) -> Self {
                value.0
            }
        }
        impl AsRef<str> for $ty {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }
        impl fmt::Display for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}
string_accessors!(Hostname, HostnameError);
string_accessors!(RepositoryName, RepositoryNameError);

/// General even-length hex text. Manifest digests use the stricter ContentHash type.
///
/// Accepts only ASCII hexadecimal characters (`0`–`9`, `a`–`f`, `A`–`F`) and
/// stores them in lowercase. The empty string is valid general hex text; it is
/// not a valid [`crate::ContentHash`] or [`crate::RootPathMd5`].
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(try_from = "String")]
pub struct HexString(String);
impl HexString {
    /// Validate and lowercase hexadecimal text.
    ///
    /// # Errors
    /// Rejects non-hex characters and odd lengths.
    pub fn new(s: &str) -> Result<Self, ManifestError> {
        s.parse()
    }
}
impl TryFrom<String> for HexString {
    type Error = ManifestError;
    fn try_from(mut s: String) -> Result<Self, Self::Error> {
        if !s.len().is_multiple_of(2) || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(ManifestError::InvalidHex(s));
        }
        s.make_ascii_lowercase();
        Ok(Self(s))
    }
}
string_accessors!(HexString, ManifestError);

/// A server's timestamp claim. Unrecognized/localized text is retained without
/// pretending it specifies a UTC instant. Serde always recomputes the state.
///
/// CVMFS JSON timestamps are often produced by the server's `date` command, so
/// their formatting and timezone names can depend on that server's locale.
/// This wrapper preserves the original text even when it cannot be interpreted.
/// [`Self::datetime`] accepts recognized RFC 2822 dates and GNU date-style strings
/// with UTC, GMT, or numeric offsets. Unknown or ambiguous zone names stay unparsed.
/// [`Self::try_into_datetime`] reports an error when no instant is available.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub struct ReportedTimestamp {
    raw: String,
    instant: Option<Timestamp>,
}

fn parse_timestamp(raw: &str) -> Option<Timestamp> {
    // RFC 2822 allows obsolete zone names. Never let an unknown abbreviation
    // turn into an implicit zero offset. A trailing RFC comment is immaterial.
    let date = raw.split_once('(').map_or(raw, |(date, _)| date);
    let zone = date.split_ascii_whitespace().next_back()?;
    if zone.starts_with(['+', '-']) || matches!(zone, "UTC" | "GMT" | "UT" | "Z") {
        return rfc2822::DateTimeParser::new().parse_timestamp(raw).ok();
    }

    // GNU date puts the offset before the year. Keep localized zones as text.
    let format = match raw.split_ascii_whitespace().rev().nth(1)? {
        "UTC" => "%a %b %e %H:%M:%S UTC %Y",
        "GMT" => "%a %b %e %H:%M:%S GMT %Y",
        _ => return Timestamp::strptime("%a %b %e %H:%M:%S %z %Y", raw).ok(),
    };
    let local = jiff::civil::DateTime::strptime(format, raw).ok()?;
    jiff::tz::Offset::UTC.to_timestamp(local).ok()
}

impl ReportedTimestamp {
    /// Preserve the supplied text even if its time zone cannot be resolved.
    pub fn new(raw: String) -> Self {
        Self {
            instant: parse_timestamp(&raw),
            raw,
        }
    }
    /// Original text as reported by the server.
    pub fn as_str(&self) -> &str {
        &self.raw
    }
    /// The UTC instant, if the reported text includes a recognized offset.
    pub fn datetime(&self) -> Option<Timestamp> {
        self.instant
    }
    /// Require a UTC instant while retaining the original value for diagnostics.
    ///
    /// # Errors
    /// Returns [`ScrapeError::ConversionError`] for unsupported dates and zones.
    pub fn try_into_datetime(&self) -> Result<Timestamp, ScrapeError> {
        self.instant.ok_or_else(|| ScrapeError::ConversionError(format!(
            "timestamp {:?} has an unsupported format or unresolved timezone; use UTC or a numeric offset", self.raw)))
    }
}
impl Serialize for ReportedTimestamp {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.raw)
    }
}
impl From<String> for ReportedTimestamp {
    fn from(s: String) -> Self {
        Self::new(s)
    }
}
impl From<ReportedTimestamp> for String {
    fn from(value: ReportedTimestamp) -> Self {
        value.raw
    }
}
impl fmt::Display for ReportedTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Compatibility wrapper; new models use `Option<ReportedTimestamp>` directly.
///
/// Retains the old optional-string shape while distinguishing absent data from
/// a present but unparseable value. [`Self::try_into_datetime`] returns `Ok(None)`
/// for absence, `Ok(Some(_))` for a recognized instant, and an error for unresolved
/// text. [`Self::as_ref`] always permits access to the original text when present.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(transparent)]
#[deprecated(
    since = "0.2.0",
    note = "use Option<ReportedTimestamp> to preserve missing and unparsed values"
)]
pub struct MaybeRfc2822DateTime(Option<ReportedTimestamp>);
#[expect(deprecated, reason = "retain the legacy wrapper during migration")]
impl MaybeRfc2822DateTime {
    /// Wrap optional server text.
    pub fn new(value: Option<String>) -> Self {
        Self(value.map(ReportedTimestamp::new))
    }
    /// Borrow the underlying observation if present.
    pub fn as_ref(&self) -> Option<&ReportedTimestamp> {
        self.0.as_ref()
    }
    /// Convert a present timestamp.
    ///
    /// # Errors
    /// Returns an error for text with an unsupported format or zone.
    pub fn try_into_datetime(&self) -> Result<Option<Timestamp>, ScrapeError> {
        self.0
            .as_ref()
            .map(ReportedTimestamp::try_into_datetime)
            .transpose()
    }
    /// Whether any text was supplied, including unparseable values.
    pub fn is_some(&self) -> bool {
        self.0.is_some()
    }
    /// Whether the server supplied no value.
    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }
}
#[expect(deprecated, reason = "retain the legacy display implementation")]
impl fmt::Display for MaybeRfc2822DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(value) = &self.0 {
            value.fmt(f)
        } else {
            Ok(())
        }
    }
}
