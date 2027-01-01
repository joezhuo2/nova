use std::net::Ipv4Addr;

pub fn host(url: &str) -> Option<String> {
    let url = url.trim().to_ascii_lowercase();
    let rest = url.strip_prefix("https:").or_else(|| url.strip_prefix("http:"))?.trim_start_matches(['/', '\\']);
    let site = &rest[..rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len())];
    let port = if url.starts_with("https") { ":443" } else { ":80" };
    let host = crate::ui::media::unescape(site.rsplit('@').next().unwrap_or_default()).to_ascii_lowercase();
    Some(host.strip_suffix(port).unwrap_or(&host).into())
}

fn name(host: &str) -> &str {
    match host.rfind(']') {
        Some(end) => &host[..=end],
        None => host.split(':').next().unwrap_or_default(),
    }
}

pub fn file(url: &str) -> bool {
    url.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:"))
}

pub fn site(url: &str) -> Option<String> {
    let url = url.trim();
    if url.is_empty() || file(url) {
        return None;
    }
    let Some(host) = host(url) else { return Some(url.split(':').next().unwrap_or_default().to_ascii_lowercase()) };
    let (name, port) = host.split_at(name(&host).len());
    let name = name.trim_end_matches('.');
    let here = name.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
    let local = here || name == "localhost" || name.ends_with(".localhost") || name == "[::1]";
    (!local).then(|| format!("{}{port}", name.strip_prefix("www.").unwrap_or(name)))
}

pub fn claude(url: &str) -> bool {
    let host = host(url).unwrap_or_default();
    let name = name(&host).trim_end_matches('.');
    ["claude.ai", "claude.com", "console.anthropic.com"].iter().any(|d| name.strip_suffix(d).is_some_and(|h| h.is_empty() || h.ends_with('.')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_and_its_files_count_as_local() {
        for url in ["", "http://localhost:5173/a", "https://app.localhost", "http://127.0.0.1:3000", "http://127.8.0.1/", "http://[::1]:9000/", "http://0.0.0.0:80", "http://localhost.:5173/", "file:///w/a.md", "FILE:///w/a.md"] {
            assert_eq!(site(url), None, "{url}");
        }
        for (url, is) in [
            ("https://www.linkedin.com/feed/?a=1", "linkedin.com"),
            ("https://X.com/home", "x.com"),
            ("https://x.com:443", "x.com"),
            ("https://x.com:8443/", "x.com:8443"),
            ("https://localhost@evil.com/", "evil.com"),
            ("https://evil.com\\@localhost/", "evil.com"),
            ("https://127.0.0.1.evil.com/", "127.0.0.1.evil.com"),
            ("https://localhost.evil.com", "localhost.evil.com"),
            ("http://192.168.0.1/admin", "192.168.0.1"),
            ("http://[2001:db8::1]:80/", "[2001:db8::1]"),
            ("https:////evil.com/a", "evil.com"),
            ("https:/\\/evil.com", "evil.com"),
            ("https://www.bank.com./a", "bank.com"),
            ("https://bank.com.:8443/", "bank.com:8443"),
            ("https://ev%69l.com/", "evil.com"),
            ("about:blank", "about"),
            ("blob:https://x.com/1", "blob"),
        ] {
            assert_eq!(site(url).as_deref(), Some(is), "{url}");
        }
    }

    #[test]
    fn claude_pages_are_known_by_their_host() {
        assert!(["https://claude.ai/code", "https://platform.CLAUDE.com/x", "https://user@claude.ai:443", "https://claude.ai./"].iter().all(|u| claude(u)));
        assert!(!["https://notclaude.ai", "https://claude.ai.example.com/", "https://example.com/claude.ai", "file:///claude.ai"].iter().any(|u| claude(u)));
    }
}
