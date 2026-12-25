//! The part of WebDAV a read-only CalDAV client needs: authenticated
//! `PROPFIND` and `REPORT` requests and multistatus answers.
//!
//! **Where the password goes.** Requests carry the password, and every
//! address after the first comes from the server (redirects and `href`s), so
//! [`Dav::check`] runs before each request. The password goes only to:
//! - the scheme, host and port the user gave;
//! - `pNN-caldav.icloud.com` when the user gave `caldav.icloud.com`, because
//!   iCloud keeps each account on such a host.
//!
//! Anything else is refused, also a parent domain or a sibling host.

use futures_util::StreamExt;
use reqwest::StatusCode;
use reqwest::header::{CONTENT_TYPE, LOCATION};
use roxmltree::{Document, Node, ParsingOptions};
use thyme_auth::Secret;
use url::Url;

use crate::ProviderError;
use crate::net::{net_err, status_err};

/// Largest answer we read. It covers one calendar for about 18 days.
pub(crate) const MAX_BODY: usize = 4 * 1024 * 1024;
/// Most XML nodes per answer.
const MAX_NODES: u32 = 100_000;
/// Most attributes per answer. The parser has no limit of its own, and a
/// million of them take 70 MB.
const MAX_ATTRIBUTES: usize = 50_000;
/// Deepest XML nesting. Real answers use under ten levels.
const MAX_DEPTH: u32 = 32;
const MAX_REDIRECTS: usize = 5;

pub(crate) const NS_DAV: &str = "DAV:";
pub(crate) const NS_CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
/// `getctag` and the sharing markers.
pub(crate) const NS_CS: &str = "http://calendarserver.org/ns/";
/// `calendar-color`.
pub(crate) const NS_APPLE: &str = "http://apple.com/ns/ical/";

const ICLOUD: &str = "caldav.icloud.com";

/// The methods we use. Both only read.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Method {
    Propfind,
    Report,
}

/// Check a server address the user typed.
pub(crate) fn server_url(raw: &str, allow_http: bool) -> Result<Url, &'static str> {
    let url = Url::parse(raw.trim()).map_err(|_| "the server address is not a URL")?;
    if url.scheme() != "https" && !(allow_http && url.scheme() == "http") {
        return Err("the server address must start with https://");
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("the server address must not contain a user or password");
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("the server address must not contain ? or #");
    }
    Ok(url)
}

/// Whether `host` is one of iCloud's per-account hosts.
fn is_icloud_partition(host: &str) -> bool {
    host.strip_suffix(ICLOUD)
        .and_then(|p| p.strip_prefix('p')?.strip_suffix('-'))
        .is_some_and(|n| (1..=4).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether a password for `given` may go to `target`.
fn may_send(given: &Url, target: &Url) -> bool {
    if !target.username().is_empty() || target.password().is_some() {
        return false;
    }
    if given.origin() == target.origin() {
        return true;
    }
    let port = |u: &Url| u.port_or_known_default() == Some(443);
    given.scheme() == "https"
        && target.scheme() == "https"
        && port(given)
        && port(target)
        && given.host_str() == Some(ICLOUD)
        && target.host_str().is_some_and(is_icloud_partition)
}

/// One account's connection.
#[derive(Debug)]
pub(crate) struct Dav {
    http: reqwest::Client,
    server: Url,
    username: String,
    password: Secret,
}

impl Dav {
    /// `http` must not follow redirects by itself.
    pub(crate) fn new(
        http: reqwest::Client,
        server: Url,
        username: String,
        password: Secret,
    ) -> Self {
        Self {
            http,
            server,
            username,
            password,
        }
    }

    pub(crate) fn server(&self) -> &Url {
        &self.server
    }

    /// Resolve an address the server gave and refuse one that must not get
    /// the password.
    pub(crate) fn check(&self, base: &Url, href: &str) -> Result<Url, ProviderError> {
        let url = base
            .join(href.trim())
            .map_err(|_| ProviderError::Parse("the server sent a bad address".to_owned()))?;
        if may_send(&self.server, &url) {
            Ok(url)
        } else {
            Err(ProviderError::Rejected(
                "the server points to another host, which must not get this password; \
                 if you trust that host, use its address for the account"
                    .to_owned(),
            ))
        }
    }

    /// Send a request, following redirects with the same method, and return
    /// where the answer came from and its text.
    pub(crate) async fn send(
        &self,
        method: Method,
        url: &Url,
        depth: &'static str,
        body: &str,
    ) -> Result<(Url, String), ProviderError> {
        let name: &[u8] = match method {
            Method::Propfind => b"PROPFIND",
            Method::Report => b"REPORT",
        };
        let method = reqwest::Method::from_bytes(name)
            .map_err(|_| ProviderError::Unsupported("the request method"))?;
        let mut url = self.check(url, "")?;
        for _ in 0..=MAX_REDIRECTS {
            let resp = self
                .http
                .request(method.clone(), url.clone())
                .basic_auth(&self.username, Some(self.password.expose()))
                .header("Depth", depth)
                .header(CONTENT_TYPE, "application/xml; charset=utf-8")
                .body(body.to_owned())
                .send()
                .await
                .map_err(net_err)?;
            match resp.status() {
                StatusCode::MOVED_PERMANENTLY
                | StatusCode::FOUND
                | StatusCode::TEMPORARY_REDIRECT
                | StatusCode::PERMANENT_REDIRECT => {
                    let to = resp.headers().get(LOCATION).and_then(|l| l.to_str().ok());
                    let to = to.ok_or_else(|| status_err(resp.status()))?;
                    url = self.check(&url, to)?;
                }
                s if s.is_success() => return Ok((url, read_text(resp).await?)),
                // Only 401 means the password is wrong. 403 can be one
                // address or report the server doesn't offer.
                StatusCode::FORBIDDEN => return Err(ProviderError::Http(403)),
                s => return Err(status_err(s)),
            }
        }
        Err(ProviderError::Rejected("too many redirects".to_owned()))
    }
}

async fn read_text(resp: reqwest::Response) -> Result<String, ProviderError> {
    let mut body = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(net_err)?;
        if body.len() + chunk.len() > MAX_BODY {
            return Err(ProviderError::Parse(
                "the server's answer is too large".to_owned(),
            ));
        }
        body.extend_from_slice(&chunk);
    }
    String::from_utf8(body).map_err(|_| not_dav())
}

fn not_dav() -> ProviderError {
    ProviderError::Parse("the answer is not a CalDAV answer".to_owned())
}

/// Parse an answer. DTDs, and so entities, are refused. The errors hold no
/// part of the answer.
pub(crate) fn parse(text: &str) -> Result<Document<'_>, ProviderError> {
    let opt = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        entity_resolver: None,
    };
    let text = text.trim_start_matches('\u{feff}');
    if attributes(text) > MAX_ATTRIBUTES {
        return Err(ProviderError::Parse(
            "the server's answer is too large".to_owned(),
        ));
    }
    let doc = Document::parse_with_options(text, opt).map_err(|e| match e {
        roxmltree::Error::NodesLimitReached => {
            ProviderError::Parse("the server's answer is too large".to_owned())
        }
        _ => not_dav(),
    })?;
    if !doc.root_element().has_tag_name((NS_DAV, "multistatus")) || too_deep(&doc) {
        return Err(not_dav());
    }
    Ok(doc)
}

/// How many attributes the tags of `text` have, without parsing it. Broken
/// XML may give a wrong count; the parser refuses it afterwards.
fn attributes(text: &str) -> usize {
    let mut count = 0;
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        let skip = [("<!--", "-->"), ("<![CDATA[", "]]>")]
            .into_iter()
            .find(|(open, _)| rest.starts_with(open));
        if let Some((open, close)) = skip {
            let Some(end) = rest[open.len()..].find(close) else {
                break;
            };
            rest = &rest[open.len() + end + close.len()..];
            continue;
        }
        let mut quote = None;
        let mut end = rest.len();
        for (i, b) in rest.bytes().enumerate() {
            match (quote, b) {
                (Some(q), _) if q == b => quote = None,
                (None, b'"' | b'\'') => quote = Some(b),
                (None, b'=') => count += 1,
                (None, b'>') => {
                    end = i + 1;
                    break;
                }
                _ => {}
            }
        }
        rest = &rest[end..];
    }
    count
}

fn too_deep(doc: &Document<'_>) -> bool {
    let mut node = doc.root_element();
    let mut depth = 0;
    loop {
        if let Some(child) = node.first_child() {
            node = child;
            depth += 1;
            if depth > MAX_DEPTH {
                return true;
            }
            continue;
        }
        while node.next_sibling().is_none() {
            let Some(parent) = node.parent().filter(|_| depth > 0) else {
                return false;
            };
            node = parent;
            depth -= 1;
        }
        match node.next_sibling() {
            Some(next) if depth > 0 => node = next,
            _ => return false,
        }
    }
}

/// One `response` of a multistatus.
#[derive(Clone, Copy)]
pub(crate) struct Response<'a, 'x>(Node<'a, 'x>);

pub(crate) fn responses<'a, 'x>(
    doc: &'a Document<'x>,
) -> impl Iterator<Item = Response<'a, 'x>> + use<'a, 'x> {
    doc.root_element()
        .children()
        .filter(|n| n.has_tag_name((NS_DAV, "response")))
        .map(Response)
}

pub(crate) fn child<'a, 'x>(node: Node<'a, 'x>, ns: &str, name: &str) -> Option<Node<'a, 'x>> {
    node.children().find(|n| n.has_tag_name((ns, name)))
}

/// The code of a `status` child, such as `HTTP/1.1 200 OK`.
fn status(node: Node<'_, '_>) -> Option<u16> {
    let line = child(node, NS_DAV, "status")?.text()?;
    line.split_whitespace().nth(1)?.parse().ok()
}

impl<'a, 'x> Response<'a, 'x> {
    pub(crate) fn href(self) -> Option<&'a str> {
        child(self.0, NS_DAV, "href")?.text().map(str::trim)
    }

    /// Status of the whole response; most have one per property group.
    pub(crate) fn status(self) -> Option<u16> {
        status(self.0)
    }

    /// A property the server returned with status 200.
    pub(crate) fn prop(self, ns: &str, name: &str) -> Option<Node<'a, 'x>> {
        self.0
            .children()
            .filter(|n| n.has_tag_name((NS_DAV, "propstat")))
            .filter(|n| status(*n).is_none_or(|s| s == 200))
            .filter_map(|n| child(n, NS_DAV, "prop"))
            .find_map(|n| child(n, ns, name))
    }

    /// The text of a property, trimmed, if there is any.
    pub(crate) fn text(self, ns: &str, name: &str) -> Option<&'a str> {
        let text = self.prop(ns, name)?.text()?.trim();
        (!text.is_empty()).then_some(text)
    }

    /// The first `href` inside a property.
    pub(crate) fn prop_href(self, ns: &str, name: &str) -> Option<&'a str> {
        child(self.prop(ns, name)?, NS_DAV, "href")?
            .text()
            .map(str::trim)
    }
}

/// Decode `%XX`, so `user%40example.com` and `user@example.com` compare
/// equal. Bad escapes stay as they are.
pub(crate) fn percent_decode(s: &str) -> String {
    let hex = |b: Option<&u8>| char::from(*b?).to_digit(16);
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let pair = (b == b'%')
            .then(|| Some(hex(bytes.get(i + 1))? * 16 + hex(bytes.get(i + 2))?))
            .flatten()
            .and_then(|n| u8::try_from(n).ok());
        out.push(pair.unwrap_or(b));
        i += if pair.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn the_password_goes_only_to_the_given_server() {
        let ok = |a: &str, b: &str| may_send(&url(a), &url(b));
        assert!(ok("https://dav.example.com/", "https://dav.example.com/x/"));
        assert!(ok(
            "https://dav.example.com/",
            "https://DAV.example.com:443/x"
        ));
        for other in [
            "http://dav.example.com/",
            "https://dav.example.com:8443/",
            "https://example.com/",
            "https://a.dav.example.com/",
            "https://dav.example.com.evil.example/",
            "https://caldav.example.com/",
            "https://user@dav.example.com/",
            "https://user:pw@dav.example.com/",
            "https://p12-caldav.icloud.com/",
            "ftp://dav.example.com/",
        ] {
            assert!(!ok("https://dav.example.com/", other), "{other}");
        }
    }

    #[test]
    fn icloud_may_use_its_partition_hosts_only() {
        let from = |a: &str, b: &str| may_send(&url(a), &url(b));
        let icloud = "https://caldav.icloud.com/";
        for ok in [
            "https://p12-caldav.icloud.com/1/calendars/",
            "https://p140-caldav.icloud.com:443/1/",
        ] {
            assert!(from(icloud, ok), "{ok}");
        }
        for bad in [
            "http://p12-caldav.icloud.com/",
            "https://p12-caldav.icloud.com:8443/",
            "https://p-caldav.icloud.com/",
            "https://px1-caldav.icloud.com/",
            "https://p12345-caldav.icloud.com/",
            "https://p12-caldav.icloud.com.evil.example/",
            "https://evil.p12-caldav.icloud.com/",
            "https://p12-caldav-icloud.com/",
            "https://www.icloud.com/",
            "https://p12-contacts.icloud.com/",
        ] {
            assert!(!from(icloud, bad), "{bad}");
        }
        // The exception doesn't lead back or sideways.
        assert!(!from("https://p12-caldav.icloud.com/", icloud));
        assert!(!from(
            "https://p12-caldav.icloud.com/",
            "https://p13-caldav.icloud.com/"
        ));
        assert!(!from(
            "https://caldav.icloud.com.evil.example/",
            "https://p12-caldav.icloud.com/"
        ));
    }

    #[test]
    fn checks_the_address_the_user_types() {
        assert!(server_url(" https://dav.example.com/x/ ", false).is_ok());
        for bad in [
            "dav.example.com",
            "http://dav.example.com/",
            "https://me:pw@dav.example.com/",
            "https://me@dav.example.com/",
            "https://dav.example.com/?token=1",
            "",
        ] {
            assert!(server_url(bad, false).is_err(), "{bad}");
        }
    }

    #[test]
    fn hostile_xml_is_refused() {
        let wrap = |inner: &str| format!("<d:multistatus xmlns:d='DAV:'>{inner}</d:multistatus>");
        assert!(parse(&wrap("")).is_ok());
        assert!(parse(&format!("\u{feff}{}", wrap(""))).is_ok());
        let entity = |dtd: &str| format!("{dtd}{}", wrap("<d:x>&a;</d:x>"));
        let deep = |n: usize| wrap(&format!("{}{}", "<a>".repeat(n), "</a>".repeat(n)));
        for bad in [
            String::new(),
            "<html><body>secretword</body></html>".to_owned(),
            "<multistatus/>".to_owned(),
            wrap("<d:response>"),
            entity("<!DOCTYPE x [<!ENTITY a 'secretword'>]>"),
            entity("<!DOCTYPE x [<!ENTITY a SYSTEM 'file:///etc/hostname'>]>"),
            entity("<!DOCTYPE x SYSTEM 'https://evil.example/x.dtd'>"),
            wrap("&secretword;"),
            deep(MAX_DEPTH as usize + 1),
            deep(20_000),
            wrap(&"<a/>".repeat(MAX_NODES as usize)),
        ] {
            let e = parse(&bad).expect_err("refused");
            assert!(!format!("{e} {e:?}").contains("secretword"));
        }
        assert!(parse(&deep(MAX_DEPTH as usize - 1)).is_ok());
    }

    #[test]
    fn counts_attributes_in_tags_only() {
        assert_eq!(attributes("<a b='1' c=\"x=y>z\">d=e<f g='<h i=>'/></a>"), 3);
        assert_eq!(
            attributes("<!-- <a b='1'> --><![CDATA[<a b='1'>]]><c d=''/>"),
            1
        );
        assert_eq!(attributes("a=b <!-- <a b='1'>"), 0);
        assert_eq!(attributes("<a b='1"), 1);
    }

    #[test]
    fn reads_only_properties_that_were_found() {
        let doc = parse(
            "<multistatus xmlns='DAV:'><response><href> /a/ </href>\
             <propstat><prop><displayname/></prop><status>HTTP/1.1 404 Not Found</status></propstat>\
             <propstat><prop><owner><href>/me/</href></owner><x> y </x></prop>\
             <status>HTTP/1.1 200 OK</status></propstat></response>\
             <response><href>/b/</href><status>HTTP/1.1 507 Insufficient Storage</status></response>\
             </multistatus>",
        )
        .unwrap();
        let all: Vec<_> = responses(&doc).collect();
        assert_eq!(all[0].href(), Some("/a/"));
        assert!(all[0].prop(NS_DAV, "displayname").is_none());
        assert_eq!(all[0].prop_href(NS_DAV, "owner"), Some("/me/"));
        assert_eq!(all[0].text(NS_DAV, "x"), Some("y"));
        assert_eq!((all[0].status(), all[1].status()), (None, Some(507)));
    }

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(percent_decode("a%40b%2Fc"), "a@b/c");
        assert_eq!(percent_decode("%C3%A9 %zz %4"), "é %zz %4");
        assert_eq!(percent_decode("%ff"), "%ff");
    }
}
