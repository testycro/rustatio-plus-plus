//! The proxy of a run. A run asked to go through a proxy never contacts a tracker without it.

use rustatio_core::{proxy, reqwest, ProxySettings};

/// Environment variable read when `--proxy` is not given: the command line of a process, and so
/// its password, can be read by the other users of the computer.
pub const PROXY_VARIABLE: &str = "RUSTATIO_PROXY";

/// The proxy asked for, by the option first, then by the environment.
pub fn wanted(option: Option<String>, environment: Option<String>) -> Option<ProxySettings> {
    let url = option.or(environment).filter(|url| !url.trim().is_empty())?;
    Some(ProxySettings { enabled: true, url: url.trim().to_string(), ..ProxySettings::default() })
}

/// The client of the trackers. UDP trackers are refused with a proxy: UDP does not go through it.
pub fn client(settings: Option<&ProxySettings>) -> Result<Option<reqwest::Client>, String> {
    let Some(settings) = settings else {
        return Ok(None);
    };
    let client = proxy::build_client(Some(settings))?;
    proxy::set_in_use(settings);
    Ok(Some(client))
}

/// A session that ran through a proxy does not go on without one by mistake: the trackers would
/// see the address it was hiding.
pub fn check_session(proxied: bool, proxy: Option<&ProxySettings>) -> Result<(), String> {
    if proxied && proxy.is_none() {
        return Err(format!(
            "The session of this torrent ran through a proxy: give it again with --proxy or \
             {PROXY_VARIABLE}, or use --no-proxy to contact the tracker directly"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{check_session, client, wanted};

    #[test]
    fn the_option_comes_before_the_environment() {
        let url = |option: Option<&str>, environment: Option<&str>| {
            wanted(option.map(String::from), environment.map(String::from)).map(|p| p.url)
        };
        assert_eq!(
            url(Some("socks5h://a:1"), Some("socks5h://b:2")).as_deref(),
            Some("socks5h://a:1")
        );
        assert_eq!(url(None, Some(" socks5h://b:2 ")).as_deref(), Some("socks5h://b:2"));
        assert_eq!(url(None, Some("")), None);
    }

    #[test]
    fn a_proxy_that_cannot_be_used_is_an_error() {
        let settings = wanted(Some("http://a:1".to_string()), None);
        assert!(client(settings.as_ref()).is_err());
        assert!(client(None).is_ok_and(|client| client.is_none()));
    }

    #[test]
    fn a_session_behind_a_proxy_does_not_go_on_without_it() {
        let proxy = wanted(Some("socks5h://a:1".to_string()), None);
        assert!(check_session(true, None).is_err());
        assert!(check_session(true, proxy.as_ref()).is_ok());
        assert!(check_session(false, None).is_ok());
    }
}
