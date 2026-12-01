//! Link targets accepted by interactive document features.

use serde::{Deserialize, Serialize};

use crate::object_data::{MAX_LINK_BYTES, PAGE_LINK_PREFIX};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum LinkTarget {
    External(String),
    Page(String),
}

/// Validates a link before it is stored or activated.
///
/// Existing imported object data is intentionally not passed through this
/// policy: draw.io links may be preserved even when Thinoda will not open them.
pub fn parse_link(raw: &str) -> Result<LinkTarget, String> {
    if raw.trim().is_empty()
        || raw.len() > MAX_LINK_BYTES
        || raw.chars().any(char::is_control)
        || raw.chars().any(char::is_whitespace)
    {
        return Err("invalid link".into());
    }

    if let Some(page_id) = raw.strip_prefix(PAGE_LINK_PREFIX) {
        if page_id.is_empty() || page_id.contains(',') {
            return Err("invalid internal page link".into());
        }
        return Ok(LinkTarget::Page(page_id.to_owned()));
    }

    let (scheme, rest) = raw.split_once(':').ok_or_else(|| {
        "link must use http, https, mailto, or an internal page target".to_owned()
    })?;
    if scheme.eq_ignore_ascii_case("mailto") {
        if rest.is_empty() || rest.starts_with("//") {
            return Err("invalid mailto link".into());
        }
        return Ok(LinkTarget::External(raw.to_owned()));
    }
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err("unsupported link scheme".into());
    }

    let authority_and_path = rest
        .strip_prefix("//")
        .ok_or_else(|| "web link must include an authority".to_owned())?;
    let authority = authority_and_path
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err("invalid web link authority".into());
    }

    Ok(LinkTarget::External(raw.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_explicit_external_and_internal_targets() {
        assert_eq!(
            parse_link("https://example.com/a?q=1").unwrap(),
            LinkTarget::External("https://example.com/a?q=1".into())
        );
        assert_eq!(
            parse_link("MAILTO:person@example.com").unwrap(),
            LinkTarget::External("MAILTO:person@example.com".into())
        );
        assert_eq!(
            parse_link("data:page/id,abc-1").unwrap(),
            LinkTarget::Page("abc-1".into())
        );
    }

    #[test]
    fn rejects_unsafe_or_malformed_targets() {
        for value in [
            "javascript:alert(1)",
            "data:text/html,hi",
            "file:///etc/passwd",
            "https:example.com",
            "https:///path",
            "https://user@example.com",
            "mailto:",
            "https://example.com/\n",
        ] {
            assert!(parse_link(value).is_err(), "{value}");
        }
    }
}
