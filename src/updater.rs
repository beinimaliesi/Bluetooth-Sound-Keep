use std::cmp::Ordering;
use std::time::Duration;

pub const RELEASES_LATEST_URL: &str =
    "https://github.com/beinimaliesi/Bluetooth-Sound-Keep/releases/latest";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub tag: String,
    pub release_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate,
    UpdateAvailable(UpdateInfo),
    Failed(String),
}

/// Checks the latest GitHub Release by reading the 302 `Location` redirect header
/// of `/releases/latest` (no GitHub REST API rate limit, no JSON parsing needed).
pub fn check_latest_release() -> UpdateCheckOutcome {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(8)))
        .build();
    let agent = ureq::Agent::new_with_config(config);

    let resp = match agent
        .get(RELEASES_LATEST_URL)
        .header(
            "User-Agent",
            &format!("Bluetooth-Sound-Keep/{CURRENT_VERSION}"),
        )
        .call()
    {
        Ok(resp) => resp,
        Err(err) => return UpdateCheckOutcome::Failed(err.to_string()),
    };

    let status = resp.status().as_u16();
    if status == 404 {
        return UpdateCheckOutcome::UpToDate;
    }

    if (300..400).contains(&status) {
        let Some(location) = resp
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
        else {
            return UpdateCheckOutcome::Failed("Missing redirect Location header".to_string());
        };

        let Some(tag) = extract_tag_from_location(location) else {
            // e.g. redirected to /releases when no release has been published yet
            return UpdateCheckOutcome::UpToDate;
        };

        let latest_version = normalize_version(&tag).to_string();
        if is_newer_version(CURRENT_VERSION, &latest_version) {
            let release_url = if location.starts_with("http://") || location.starts_with("https://")
            {
                location.to_string()
            } else {
                format!("https://github.com{location}")
            };
            return UpdateCheckOutcome::UpdateAvailable(UpdateInfo {
                latest_version,
                tag,
                release_url,
            });
        }

        return UpdateCheckOutcome::UpToDate;
    }

    UpdateCheckOutcome::Failed(format!("Unexpected HTTP status: {status}"))
}

fn extract_tag_from_location(location: &str) -> Option<String> {
    let marker = "/releases/tag/";
    let idx = location.find(marker)?;
    let rest = &location[idx + marker.len()..];
    let tag = rest
        .split(['?', '#', '/'])
        .next()
        .unwrap_or("")
        .trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_string())
    }
}

fn normalize_version(raw: &str) -> &str {
    raw.trim().trim_start_matches(['v', 'V'])
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedVersion {
    core: Vec<u64>,
    prerelease: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let s = normalize_version(raw);
    if s.is_empty() {
        return None;
    }
    // Strip build metadata (+...)
    let s = s.split('+').next().unwrap_or(s);
    let (core_str, prerelease) = match s.split_once('-') {
        Some((c, pre)) => (c, Some(pre.to_string())),
        None => (s, None),
    };

    let mut core = Vec::new();
    for part in core_str.split('.') {
        let num = part.parse::<u64>().ok()?;
        core.push(num);
    }
    if core.is_empty() {
        return None;
    }
    Some(ParsedVersion { core, prerelease })
}

fn compare_versions(a: &ParsedVersion, b: &ParsedVersion) -> Ordering {
    let max_len = a.core.len().max(b.core.len());
    for i in 0..max_len {
        let av = a.core.get(i).copied().unwrap_or(0);
        let bv = b.core.get(i).copied().unwrap_or(0);
        match av.cmp(&bv) {
            Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }

    // Stable release > prerelease of same core version
    match (&a.prerelease, &b.prerelease) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(ap), Some(bp)) => ap.cmp(bp),
    }
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_version(current), parse_version(candidate)) else {
        return false;
    };
    compare_versions(&cand, &cur) == Ordering::Greater
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_tag_from_github_redirect() {
        assert_eq!(
            extract_tag_from_location(
                "https://github.com/beinimaliesi/Bluetooth-Sound-Keep/releases/tag/v1.2.0"
            ),
            Some("v1.2.0".to_string())
        );
        assert_eq!(
            extract_tag_from_location(
                "https://github.com/beinimaliesi/Bluetooth-Sound-Keep/releases"
            ),
            None
        );
    }

    #[test]
    fn compares_semver_correctly() {
        assert!(is_newer_version("1.0.1", "1.0.2"));
        assert!(is_newer_version("1.2.0", "1.10.0"));
        assert!(is_newer_version("1.1.0-beta.1", "1.1.0"));
        assert!(!is_newer_version("1.1.0", "1.1.0-beta.1"));
        assert!(!is_newer_version("1.0.1", "1.0.1"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
        assert!(is_newer_version("v1.0.1", "v1.1.0"));
    }
}
