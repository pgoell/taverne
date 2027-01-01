//! Shared outbound HTTP client with optional private-network SSRF protection.
//!
//! Self-hosted setups often talk to local endpoints (Ollama, vLLM, LM Studio,
//! local TTS or LibreTranslate), so private addresses stay reachable by
//! default. Cloud deployments set [`BLOCK_PRIVATE_NET`] (`1` or `true`) to
//! enforce [`Policy::PublicOnly`], which validates URL schemes and literal
//! hosts, resolves DNS through a custom [`reqwest::dns::Resolve`] that rejects
//! every non-global IP before returning validated `SocketAddr`s, and checks
//! every redirect hop.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Once, OnceLock};
use std::time::Duration;

use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

/// A streamed reply, read from its `text/event-stream` body into events.
pub(crate) mod stream;

/// The environment variable that blocks outbound requests to private,
/// loopback and link-local networks when set to `1` or `true`
/// (case-insensitive).
pub const BLOCK_PRIVATE_NET: &str = "TAVERNE_BLOCK_PRIVATE_NET";

/// The maximum number of HTTP redirects an outbound client follows.
pub const MAX_REDIRECTS: usize = 5;

static RUSTLS: Once = Once::new();

/// Hands the process rustls' `ring` provider once: reqwest is built without a
/// default crypto provider so `aws-lc` stays out of the dependency tree.
fn install_rustls() {
    RUSTLS.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Whether outbound HTTP requests may reach private, loopback and link-local
/// networks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    /// Local and private addresses are reachable, as a self-hosted setup with
    /// Ollama, vLLM or a local tool server expects.
    #[default]
    AllowPrivate,
    /// Only globally routable public IP addresses are reachable, over `http`
    /// or `https`, with validated DNS resolution and redirect hops.
    PublicOnly,
}

impl Policy {
    /// Reads [`BLOCK_PRIVATE_NET`] from the process environment, defaulting to
    /// [`Self::AllowPrivate`] when unset or false.
    pub fn from_env() -> Self {
        let raw = std::env::var(BLOCK_PRIVATE_NET).ok();
        Self::parse(raw.as_deref())
    }

    /// Parses a value for [`BLOCK_PRIVATE_NET`]: `"1"` or `"true"`
    /// (case-insensitive, trimmed) selects [`Self::PublicOnly`].
    pub fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some(text) if text == "1" || text.eq_ignore_ascii_case("true") => Self::PublicOnly,
            _ => Self::AllowPrivate,
        }
    }
}

/// Why an outbound URL or resolved address was refused under
/// [`Policy::PublicOnly`]. No variant quotes query strings or credentials.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Blocked {
    #[error("outbound URL is invalid")]
    InvalidUrl,
    #[error("outbound URL scheme {scheme:?} is not allowed; only http and https are permitted")]
    Scheme { scheme: String },
    #[error("outbound URL has no host")]
    NoHost,
    #[error("outbound host {host:?} is blocked by private-network policy")]
    PrivateHost { host: String },
    #[error("outbound IP address {ip} is blocked by private-network policy")]
    PrivateIp { ip: IpAddr },
}

/// Whether `ip` is globally routable on the public internet.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

/// Whether `ip` is globally routable IPv4 (rejecting unspecified, RFC 1918,
/// CGNAT, loopback, link-local/IMDS, IETF protocol, documentation,
/// benchmarking, multicast, reserved and broadcast ranges).
/// <https://www.iana.org/assignments/iana-ipv4-special-registry/iana-ipv4-special-registry.xhtml>
pub fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !matches!(
        (a, b, c),
        (0 | 10 | 127 | 224..=255, _, _)
            | (100, 64..=127, _)
            | (169, 254, _)
            | (172, 16..=31, _)
            | (192, 0, 0 | 2)
            | (192, 168, _)
            | (198, 18..=19, _)
            | (198, 51, 100)
            | (203, 0, 113)
    )
}

fn embedded_ipv4(high: u16, low: u16) -> Ipv4Addr {
    let [a, b] = high.to_be_bytes();
    let [c, d] = low.to_be_bytes();
    Ipv4Addr::new(a, b, c, d)
}

/// Whether `ip` is globally routable IPv6, unwrapping IPv4-mapped
/// (`::ffff:0:0/96`), NAT64 (`64:ff9b::/96`) and 6to4 (`2002::/16`) addresses
/// to check their embedded IPv4 address.
/// <https://www.iana.org/assignments/iana-ipv6-special-registry/iana-ipv6-special-registry.xhtml>
pub fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_ipv4(v4);
    }
    match ip.segments() {
        [0x0064, 0xff9b, 0, 0, 0, 0, hi, lo] => is_public_ipv4(embedded_ipv4(hi, lo)),
        [0x2002, hi, lo, ..] => is_public_ipv4(embedded_ipv4(hi, lo)),
        [0, 0, 0, 0, 0 | 0xffff, 0, ..]
        | [0x0064, 0xff9b, 0x0001, ..]
        | [0x0100, 0, 0, 0, ..]
        | [0x2001, 0x0000 | 0x0db8, ..]
        | [0x2001, 0x0002, 0, ..]
        | [0xfc00..=0xffff, ..] => false,
        _ => true,
    }
}

fn is_local_domain(host: &str) -> bool {
    let trimmed = host.trim_end_matches('.');
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("localhost")
        || trimmed
            .rsplit_once('.')
            .is_some_and(|(_, tail)| tail.eq_ignore_ascii_case("localhost"))
}

/// Validates `url` against `policy`: under [`Policy::PublicOnly`], only `http`
/// and `https` schemes are allowed and literal non-public IPs or `localhost`
/// domains are rejected before any socket is opened.
pub fn validate_url(url: &Url, policy: Policy) -> Result<(), Blocked> {
    if policy == Policy::AllowPrivate {
        return Ok(());
    }
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Blocked::Scheme {
            scheme: url.scheme().to_owned(),
        });
    }
    let Some(raw_host) = url.host_str() else {
        return Err(Blocked::NoHost);
    };
    let host = raw_host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(raw_host);
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return Err(Blocked::PrivateIp { ip });
        }
        return Ok(());
    }
    if is_local_domain(host) {
        return Err(Blocked::PrivateHost {
            host: host.to_owned(),
        });
    }
    Ok(())
}

/// Parses `raw` as a URL and validates it against `policy`.
pub fn parse_and_validate(raw: &str, policy: Policy) -> Result<Url, Blocked> {
    let url = Url::parse(raw).map_err(|_| Blocked::InvalidUrl)?;
    validate_url(&url, policy)?;
    Ok(url)
}

/// A `reqwest` redirect policy capping hops at [`MAX_REDIRECTS`] and, under
/// [`Policy::PublicOnly`], validating every redirect target before following.
pub fn redirect_policy(policy: Policy) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if let Err(blocked) = validate_url(attempt.url(), policy) {
            return attempt.error(blocked);
        }
        attempt.follow()
    })
}

/// DNS resolver that rejects any non-public address and returns only validated
/// `SocketAddr`s so hyper connects directly to the checked IP without a second
/// DNS lookup.
struct SafeResolver;

impl Resolve for SafeResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let addrs = resolve_public(&host).await?;
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}

async fn resolve_public(
    host: &str,
) -> Result<Vec<SocketAddr>, Box<dyn std::error::Error + Send + Sync>> {
    if is_local_domain(host) {
        return Err(Box::new(Blocked::PrivateHost {
            host: host.to_owned(),
        }));
    }
    let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host, 0u16)).await?.collect();
    if resolved.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrNotAvailable,
            "host resolved to no addresses",
        )
        .into());
    }
    for addr in &resolved {
        if !is_public_ip(addr.ip()) {
            return Err(Box::new(Blocked::PrivateIp { ip: addr.ip() }));
        }
    }
    Ok(resolved)
}

/// Configures an outbound [`Client`].
pub struct Builder {
    policy: Policy,
    inner: reqwest::ClientBuilder,
    custom_redirect: bool,
}

impl Builder {
    /// Starts a builder enforcing `policy`, installing rustls' `ring` provider
    /// once. Under [`Policy::PublicOnly`] it attaches the safe DNS resolver and
    /// ignores `HTTP_PROXY` and its kin: a proxy resolves the host itself, so
    /// the resolver would never see the address.
    pub fn new(policy: Policy) -> Self {
        install_rustls();
        let mut inner = reqwest::Client::builder();
        if policy == Policy::PublicOnly {
            inner = inner.no_proxy().dns_resolver(Arc::new(SafeResolver));
        }
        Self {
            policy,
            inner,
            custom_redirect: false,
        }
    }

    /// Sets a request timeout on the underlying client.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.timeout(timeout);
        self
    }

    /// Sets the `User-Agent` header sent on requests.
    #[must_use]
    pub fn user_agent(mut self, agent: &str) -> Self {
        self.inner = self.inner.user_agent(agent);
        self
    }

    /// Overrides the default [`redirect_policy`] with a caller-supplied policy.
    #[must_use]
    pub fn redirect(mut self, policy: reqwest::redirect::Policy) -> Self {
        self.inner = self.inner.redirect(policy);
        self.custom_redirect = true;
        self
    }

    /// Builds the configured [`Client`].
    pub fn build(mut self) -> Result<Client, reqwest::Error> {
        if !self.custom_redirect {
            self.inner = self.inner.redirect(redirect_policy(self.policy));
        }
        Ok(Client {
            inner: self.inner.build()?,
            policy: self.policy,
        })
    }
}

/// A shared outbound HTTP client that validates URLs, DNS answers and redirect
/// hops according to its [`Policy`].
#[derive(Clone, Debug)]
pub struct Client {
    inner: reqwest::Client,
    policy: Policy,
}

impl Client {
    /// Builds a client using [`Policy::from_env`].
    pub fn from_env() -> Self {
        Self::with_policy(Policy::from_env())
    }

    /// The process's default client enforcing `policy`, built once per policy
    /// and cloned after, so every caller shares one connection pool.
    pub fn with_policy(policy: Policy) -> Self {
        static ALLOW_PRIVATE: OnceLock<Client> = OnceLock::new();
        static PUBLIC_ONLY: OnceLock<Client> = OnceLock::new();
        let held = match policy {
            Policy::AllowPrivate => &ALLOW_PRIVATE,
            Policy::PublicOnly => &PUBLIC_ONLY,
        };
        held.get_or_init(|| {
            Builder::new(policy)
                .build()
                .expect("default outbound HTTP client builds")
        })
        .clone()
    }

    /// Returns a [`Builder`] for clients that need custom timeouts, user-agent
    /// headers or redirect policies.
    pub fn builder(policy: Policy) -> Builder {
        Builder::new(policy)
    }

    /// The [`Policy`] enforced by this client.
    pub fn policy(&self) -> Policy {
        self.policy
    }

    /// Starts a `GET` request to `url`, rejecting disallowed targets under
    /// [`Policy::PublicOnly`].
    pub fn get(&self, url: impl AsRef<str>) -> Result<reqwest::RequestBuilder, Blocked> {
        let url = url.as_ref();
        if self.policy == Policy::PublicOnly {
            let parsed = parse_and_validate(url, self.policy)?;
            return Ok(self.inner.get(parsed));
        }
        Ok(self.inner.get(url))
    }

    /// Starts a `POST` request to `url`, rejecting disallowed targets under
    /// [`Policy::PublicOnly`].
    pub fn post(&self, url: impl AsRef<str>) -> Result<reqwest::RequestBuilder, Blocked> {
        let url = url.as_ref();
        if self.policy == Policy::PublicOnly {
            let parsed = parse_and_validate(url, self.policy)?;
            return Ok(self.inner.post(parsed));
        }
        Ok(self.inner.post(url))
    }

    /// Starts a `GET` request to an already-parsed `url`, validating it first.
    pub fn get_url(&self, url: Url) -> Result<reqwest::RequestBuilder, Blocked> {
        validate_url(&url, self.policy)?;
        Ok(self.inner.get(url))
    }

    /// Starts a `POST` request to an already-parsed `url`, validating it first.
    pub fn post_url(&self, url: Url) -> Result<reqwest::RequestBuilder, Blocked> {
        validate_url(&url, self.policy)?;
        Ok(self.inner.post(url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().expect("valid IP literal")
    }

    #[test]
    fn policy_parses_env_values() {
        assert_eq!(Policy::parse(None), Policy::AllowPrivate);
        assert_eq!(Policy::parse(Some("")), Policy::AllowPrivate);
        assert_eq!(Policy::parse(Some("0")), Policy::AllowPrivate);
        assert_eq!(Policy::parse(Some("false")), Policy::AllowPrivate);
        assert_eq!(Policy::parse(Some("yes")), Policy::AllowPrivate);
        assert_eq!(Policy::parse(Some("1")), Policy::PublicOnly);
        assert_eq!(Policy::parse(Some("true")), Policy::PublicOnly);
        assert_eq!(Policy::parse(Some("TRUE")), Policy::PublicOnly);
        assert_eq!(Policy::parse(Some(" True ")), Policy::PublicOnly);
    }

    #[test]
    fn ipv4_private_and_special_ranges_are_blocked() {
        let blocked = [
            "0.0.0.0",
            "0.255.255.255",
            "10.0.0.1",
            "10.255.255.255",
            "100.64.0.1",
            "100.127.255.255",
            "127.0.0.1",
            "127.255.255.254",
            "169.254.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.1",
            "192.0.2.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "239.255.255.255",
            "240.0.0.1",
            "255.255.255.255",
        ];
        for candidate in blocked {
            assert!(!is_public_ip(ip(candidate)), "{candidate} must be blocked");
        }
    }

    #[test]
    fn ipv4_public_addresses_are_allowed() {
        let allowed = [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "100.63.255.255",
            "100.128.0.0",
            "172.15.255.255",
            "172.32.0.0",
            "192.0.1.1",
            "192.0.3.1",
            "198.17.255.255",
            "198.20.0.0",
            "223.255.255.255",
        ];
        for candidate in allowed {
            assert!(is_public_ip(ip(candidate)), "{candidate} must be allowed");
        }
    }

    #[test]
    fn ipv6_private_mapped_and_nat64_ranges_are_blocked() {
        let blocked = [
            "::",
            "::1",
            "::127.0.0.1",
            "::10.0.0.1",
            "fc00::1",
            "fd12:3456:789a::1",
            "fe80::1",
            "fec0::1",
            "ff00::1",
            "ff02::1",
            "2001:db8::1",
            "2001::1",
            "2001:2::1",
            "100::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "::ffff:10.0.0.1",
            "::ffff:0:127.0.0.1",
            "64:ff9b::10.0.0.1",
            "64:ff9b::127.0.0.1",
            "64:ff9b::169.254.169.254",
            "64:ff9b:1::1.1.1.1",
            "2002:7f00:0001::1",
            "2002:a9fe:a9fe::1",
        ];
        for candidate in blocked {
            assert!(!is_public_ip(ip(candidate)), "{candidate} must be blocked");
        }
    }

    #[test]
    fn ipv6_public_addresses_are_allowed() {
        let allowed = [
            "2606:4700::1111",
            "2001:4860:4860::8888",
            "::ffff:1.1.1.1",
            "64:ff9b::1.1.1.1",
            "2002:0101:0101::1",
        ];
        for candidate in allowed {
            assert!(is_public_ip(ip(candidate)), "{candidate} must be allowed");
        }
    }

    #[test]
    fn url_validation_blocks_schemes_literals_and_localhost_under_public_only() {
        let rejected = [
            "file:///etc/passwd",
            "ftp://1.1.1.1/file",
            "gopher://1.1.1.1/1",
            "http://169.254.169.254/latest/meta-data/",
            "http://127.0.0.1:8080/v1",
            "http://0x7f000001/v1",
            "http://2130706433/v1",
            "http://0177.0.0.1/v1",
            "http://127.1/v1",
            "http://[::1]:8080/v1",
            "http://[::ffff:127.0.0.1]/v1",
            "http://[::ffff:169.254.169.254]/v1",
            "http://[64:ff9b::10.0.0.1]/v1",
            "http://localhost:11434/v1",
            "http://LOCALHOST./v1",
            "http://ollama.localhost/v1",
        ];
        for raw in rejected {
            assert!(
                parse_and_validate(raw, Policy::PublicOnly).is_err(),
                "{raw} must be blocked"
            );
            assert!(
                parse_and_validate(raw, Policy::AllowPrivate).is_ok(),
                "{raw} must be allowed under AllowPrivate"
            );
        }
    }

    #[test]
    fn url_validation_allows_public_http_and_https() {
        let ok = [
            "https://api.openai.com/v1/chat/completions",
            "http://1.1.1.1/v1",
            "https://[2606:4700::1111]/v1",
        ];
        for raw in ok {
            assert!(
                parse_and_validate(raw, Policy::PublicOnly).is_ok(),
                "{raw} must be allowed"
            );
        }
    }

    #[tokio::test]
    async fn safe_resolver_rejects_localhost() {
        let err = resolve_public("localhost")
            .await
            .expect_err("localhost must be rejected");
        assert!(err.to_string().contains("blocked"), "{err}");
    }
}
