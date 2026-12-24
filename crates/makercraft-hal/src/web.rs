//! Is a web address alive? Used by the catalog link checker, and only when asked for.
//!
//! One request per address, no cookies, no credentials, a generic client name. Nothing about
//! the user or the project is sent: the address itself is the whole request.

use std::time::Duration;

/// Seconds to wait for one address.
pub const LINK_TIMEOUT_SECS: u64 = 10;

/// HTTP status of `url` after redirects. Asks with HEAD first and with GET when the server
/// refuses HEAD, because many sites answer HEAD with an error. `Err` is a failure to get any
/// answer (no network, no such host, timeout), which is not the same as a dead link.
pub fn http_status(url: &str) -> Result<u16, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("not an http or https address".to_string());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(LINK_TIMEOUT_SECS))
        .user_agent("link-checker")
        .build()
        .map_err(|e| format!("http client: {e}"))?;
    let head = client.head(url).send().map(|r| r.status().as_u16());
    match head {
        Ok(status) if status < 400 => Ok(status),
        _ => client
            .get(url)
            .send()
            .map(|r| r.status().as_u16())
            .map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_asked() {
        assert!(http_status("file:///etc/passwd").is_err());
        assert!(http_status("ftp://example.org").is_err());
        assert!(http_status("").is_err());
    }
}
