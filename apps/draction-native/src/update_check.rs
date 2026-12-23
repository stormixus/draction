//! Update check: fetch the latest GitHub release and compare versions.

/// The repository URL.
pub const REPO_URL: &str = "https://github.com/stormixus/draction";
/// The releases page URL.
pub const RELEASES_URL: &str = "https://github.com/stormixus/draction/releases";

/// The GitHub API endpoint for the latest release.
const LATEST_API: &str = "https://api.github.com/repos/stormixus/draction/releases/latest";

/// A GitHub release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The version without the leading "v".
    pub version: String,
    /// The HTML URL of the release.
    pub url: String,
}

/// The outcome of an update check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The current version is up to date.
    UpToDate,
    /// No releases have been published.
    NoReleases,
    /// A newer version is available.
    Available(Release),
}

/// The status of the update check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Status {
    /// Not checking.
    #[default]
    Idle,
    /// Currently checking.
    Checking,
    /// A new version is available.
    Available(Release),
}

/// Parse a version string into (major, minor, patch, is_final).
///
/// Returns None if the version is malformed. The bool is true for a final
/// version (e.g., "1.2.3") and false when there is a "-prerelease" suffix
/// (e.g., "1.2.3-beta.1"), so prereleases sort before finals.
fn parse_version(s: &str) -> Option<(u64, u64, u64, bool)> {
    let s = s.trim();
    let s = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
    let s = s.split('+').next().unwrap_or(s);

    let (version_part, prerelease) = match s.split_once('-') {
        Some((v, p)) => (v, Some(p)),
        None => (s, None),
    };

    let parts: Vec<&str> = version_part.split('.').collect();
    if parts.len() != 3 {
        return None;
    }

    let major = parts[0].parse().ok()?;
    let minor = parts[1].parse().ok()?;
    let patch = parts[2].parse().ok()?;

    let is_final = prerelease.is_none();
    Some((major, minor, patch, is_final))
}

/// Evaluate the HTTP response and determine the outcome.
fn evaluate(status: u16, body: &str, current: &str) -> Result<Outcome, String> {
    if status == 404 {
        return Ok(Outcome::NoReleases);
    }

    if !(200..300).contains(&status) {
        return Err(format!("GitHub HTTP {status}"));
    }

    #[derive(serde::Deserialize)]
    struct ReleaseJson {
        tag_name: String,
        html_url: String,
    }

    let release: ReleaseJson = serde_json::from_str(body)
        .map_err(|e| format!("Failed to parse release JSON: {e}"))?;

    let tag = release.tag_name.trim();
    let tag = tag.strip_prefix('v').or_else(|| tag.strip_prefix('V')).unwrap_or(tag);

    let current_parsed = parse_version(current)
        .ok_or_else(|| format!("Invalid current version: {current}"))?;
    let tag_parsed = parse_version(tag)
        .ok_or_else(|| format!("Invalid release tag: {}", release.tag_name))?;

    // Tuple order: a prerelease (`false`) sorts before its final version.
    if tag_parsed > current_parsed {
        // The URL goes to the OS opener, so only this repository's release
        // pages are accepted from the response.
        let url = if release.html_url.starts_with(&format!("{RELEASES_URL}/")) {
            release.html_url
        } else {
            RELEASES_URL.to_string()
        };

        Ok(Outcome::Available(Release {
            version: tag.to_string(),
            url,
        }))
    } else {
        Ok(Outcome::UpToDate)
    }
}

/// Check for updates.
pub async fn check(current: &str) -> Result<Outcome, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .user_agent("draction-native")
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(LATEST_API)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let status = response.status().as_u16();
    let body = response.text().await.map_err(|e| e.to_string())?;

    evaluate(status, &body, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "contacts GitHub; run by hand"]
    fn live_check() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let outcome = runtime.block_on(check("0.1.0"));
        println!("{outcome:?}");
        assert!(outcome.is_ok());
    }

    #[test]
    fn newer_version() {
        let body = r#"{"tag_name": "v0.2.0", "html_url": "https://github.com/stormixus/draction/releases/tag/v0.2.0"}"#;
        let result = evaluate(200, body, "0.1.0").unwrap();
        assert_eq!(result, Outcome::Available(Release {
            version: "0.2.0".to_string(),
            url: "https://github.com/stormixus/draction/releases/tag/v0.2.0".to_string(),
        }));
    }

    #[test]
    fn equal_version() {
        let body = r#"{"tag_name": "v0.1.0", "html_url": "https://github.com/stormixus/draction/releases/tag/v0.1.0"}"#;
        let result = evaluate(200, body, "0.1.0").unwrap();
        assert_eq!(result, Outcome::UpToDate);
    }

    #[test]
    fn older_version() {
        let body = r#"{"tag_name": "v0.1.0", "html_url": "https://github.com/stormixus/draction/releases/tag/v0.1.0"}"#;
        let result = evaluate(200, body, "0.2.0").unwrap();
        assert_eq!(result, Outcome::UpToDate);
    }

    #[test]
    fn v_prefix() {
        let body = r#"{"tag_name": "v1.2.3", "html_url": "https://github.com/stormixus/draction/releases/tag/v1.2.3"}"#;
        let result = evaluate(200, body, "1.2.2").unwrap();
        assert_eq!(result, Outcome::Available(Release {
            version: "1.2.3".to_string(),
            url: "https://github.com/stormixus/draction/releases/tag/v1.2.3".to_string(),
        }));
    }

    #[test]
    fn zero_ten_greater_than_zero_nine() {
        let body = r#"{"tag_name": "v0.10.0", "html_url": "https://github.com/stormixus/draction/releases/tag/v0.10.0"}"#;
        let result = evaluate(200, body, "0.9.0").unwrap();
        assert_eq!(result, Outcome::Available(Release {
            version: "0.10.0".to_string(),
            url: "https://github.com/stormixus/draction/releases/tag/v0.10.0".to_string(),
        }));
    }

    #[test]
    fn prerelease_order() {
        // 0.2.0-beta.1 < 0.2.0
        let body = r#"{"tag_name": "v0.2.0-beta.1", "html_url": "https://github.com/stormixus/draction/releases/tag/v0.2.0-beta.1"}"#;
        let result = evaluate(200, body, "0.2.0").unwrap();
        assert_eq!(result, Outcome::UpToDate);

        // 0.2.0 < 0.2.0-beta.1 is false, but 0.2.0-beta.1 < 0.2.0 is true
        let result = evaluate(200, body, "0.1.0").unwrap();
        assert_eq!(result, Outcome::Available(Release {
            version: "0.2.0-beta.1".to_string(),
            url: "https://github.com/stormixus/draction/releases/tag/v0.2.0-beta.1".to_string(),
        }));
    }

    #[test]
    fn unreadable_tag() {
        let body = r#"{"tag_name": "not-a-version", "html_url": "https://github.com/stormixus/draction/releases/tag/not-a-version"}"#;
        let result = evaluate(200, body, "0.1.0");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("not-a-version"));
    }

    #[test]
    fn not_found() {
        let result = evaluate(404, "", "0.1.0").unwrap();
        assert_eq!(result, Outcome::NoReleases);
    }

    #[test]
    fn forbidden() {
        let result = evaluate(403, "", "0.1.0");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("403"));
    }

    #[test]
    fn bad_json() {
        let result = evaluate(200, "not json", "0.1.0");
        assert!(result.is_err());
    }

    #[test]
    fn foreign_html_url_falls_back() {
        let body = r#"{"tag_name": "v0.2.0", "html_url": "https://evil.com/malware"}"#;
        let result = evaluate(200, body, "0.1.0").unwrap();
        assert_eq!(result, Outcome::Available(Release {
            version: "0.2.0".to_string(),
            url: RELEASES_URL.to_string(),
        }));
    }
}