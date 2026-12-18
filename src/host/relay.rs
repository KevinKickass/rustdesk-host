use base::config::keys::OPTION_RELAY_SERVER;
use hbb_common::{
    bail,
    config::{Config, RELAY_PORT},
    ResultType,
};

// Only the local relay dialer supplies an endpoint. The controller's IP is
// independent of the transport and remains available to the IP whitelist.
pub(crate) fn check(endpoint: Option<&str>) -> ResultType<()> {
    if !crate::server::host_relay_only() {
        return Ok(());
    }
    let configured = Config::get_option(OPTION_RELAY_SERVER);
    if !matches_configured(&configured, endpoint) {
        bail!("Host requires the configured relay");
    }
    Ok(())
}

fn matches_configured(configured: &str, endpoint: Option<&str>) -> bool {
    !configured.trim().is_empty()
        && !hbb_common::webrtc::is_webrtc_endpoint(configured)
        && endpoint.is_some_and(|target| {
            crate::check_port(target, RELAY_PORT) == crate::check_port(configured, RELAY_PORT)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_configured_endpoint_is_accepted() {
        let relay = "relay.example.org";
        assert!(matches_configured(relay, Some("relay.example.org:21117")));
        assert!(matches_configured("relay.example.org:21117", Some(relay)));
        assert!(matches_configured(
            "2001:db8::1",
            Some("[2001:db8::1]:21117")
        ));
        assert!(!matches_configured(relay, Some("relay.example.org:21118")));
        assert!(!matches_configured(relay, Some("relay.example.org.other")));
        assert!(!matches_configured("192.0.2.1", Some("192.0.2.1.nip.io")));
    }

    #[test]
    fn missing_relay_or_direct_transport_is_blocked() {
        assert!(!matches_configured("relay.example.org", None));
        assert!(!matches_configured(
            "webrtc://offer",
            Some("webrtc://offer")
        ));
        for empty in ["", "  "] {
            assert!(!matches_configured(empty, Some("id.example.org:21117")));
            assert!(!matches_configured(empty, Some(empty)));
        }
    }
}
