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

/// Seconds to wait for a list; the longest one is about 5 MB.
const LIST_TIMEOUT_SECS: u64 = 45;
/// Largest answer that is read.
const LIST_MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Text a public server answers to `fields`, sent in the address or, with `form`, as a form.
/// The client name is generic, and the fields are all that is sent.
pub fn ask(url: &str, fields: &[(&str, &str)], form: bool) -> Result<String, String> {
    use std::io::Read as _;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(LIST_TIMEOUT_SECS))
        .user_agent("makercraft-city-search")
        .https_only(true)
        // The page names the servers that are asked, so an answer may not lead to another one.
        .redirect(reqwest::redirect::Policy::custom(|next| {
            let same = next
                .previous()
                .first()
                .is_some_and(|u| u.host() == next.url().host());
            if same && next.previous().len() < 4 {
                next.follow()
            } else {
                next.stop()
            }
        }))
        .build()
        .map_err(|e| format!("http client: {e}"))?;
    let request = if form {
        client.post(url).form(fields)
    } else {
        client.get(url).query(fields)
    };
    // The address in the error text would repeat what was searched for.
    let start = std::time::Instant::now();
    let mut answer = request.send().map_err(|e| {
        if e.is_timeout() {
            "no answer in time".to_string()
        } else {
            format!("not reachable: {}", e.without_url())
        }
    })?;
    let status = answer.status().as_u16();
    if status != 200 {
        return Err(match status {
            429 | 503 | 504 => format!("the server is busy ({status}); try again in a minute"),
            _ => format!("the server answered with error {status}"),
        });
    }
    // The client's time limit is for each piece, so a slow drip needs a limit of its own.
    let mut bytes = Vec::new();
    let mut piece = [0_u8; 64 * 1024];
    loop {
        let n = answer
            .read(&mut piece)
            .map_err(|e| format!("the answer broke off: {e}"))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&piece[..n]);
        if bytes.len() as u64 > LIST_MAX_BYTES {
            return Err("the answer is too large".to_string());
        }
        if start.elapsed() > Duration::from_secs(2 * LIST_TIMEOUT_SECS) {
            return Err("the answer took too long".to_string());
        }
    }
    String::from_utf8(bytes).map_err(|_| "the answer is not text".to_string())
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
