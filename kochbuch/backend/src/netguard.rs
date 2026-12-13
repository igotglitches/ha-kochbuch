//! Recipe links come from strangers: never let them make the add-on call into the home network.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use url::{Host, Url};

pub const BLOCKED: &str = "Adressen im Heimnetz können nicht geladen werden.";
const MAX_REDIRECTS: usize = 5;

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b)) // carrier-grade NAT, VPNs
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19)))
}

fn embedded_v4(high: u16, low: u16) -> Ipv4Addr {
    Ipv4Addr::from((u32::from(high) << 16) | u32::from(low))
}

fn public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    match ip.segments() {
        [0x64, 0xff9b, 0, 0, 0, 0, high, low] => public_v4(embedded_v4(high, low)), // NAT64
        [0x2002, high, low, ..] => public_v4(embedded_v4(high, low)),               // 6to4
        [first, ..] => first & 0xe000 == 0x2000,                                    // global unicast only
    }
}

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => public_v4(ip),
        IpAddr::V6(ip) => public_v6(ip),
    }
}

/// An address written as a number never reaches the resolver, so it is checked here.
pub fn blocked_literal(url: &Url) -> bool {
    match url.host() {
        Some(Host::Ipv4(ip)) => !public_v4(ip),
        Some(Host::Ipv6(ip)) => !public_v6(ip),
        _ => false,
    }
}

/// Resolves names and drops every address that is not public.
struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.filter(|a| is_public(a.ip())).collect();
            if found.is_empty() {
                return Err(BLOCKED.into());
            }
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// Apply the checks to every request and every redirect of a client.
pub fn guard(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    builder.dns_resolver(PublicOnly).redirect(reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_REDIRECTS {
            attempt.error("zu viele Weiterleitungen")
        } else if blocked_literal(attempt.url()) {
            attempt.error(BLOCKED)
        } else {
            attempt.follow()
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses() {
        for ip in ["127.0.0.1", "192.168.1.5", "10.0.0.1", "172.30.32.1", "169.254.1.1", "100.100.0.1", "0.0.0.0"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["::1", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "64:ff9b::c0a8:101", "2002:7f00:1::"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["93.184.216.34", "8.8.8.8", "2a00:1450:4001::1", "64:ff9b::808:808"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        assert!(blocked_literal(&Url::parse("http://127.1/x").unwrap()));
        assert!(blocked_literal(&Url::parse("http://[::1]:8123/").unwrap()));
        assert!(!blocked_literal(&Url::parse("https://chefkoch.de/").unwrap()));
    }

    #[tokio::test]
    async fn names_of_local_hosts_are_refused() {
        assert!(PublicOnly.resolve("localhost".parse().unwrap()).await.is_err());
    }
}
