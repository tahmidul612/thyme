//! Join: open a meeting link with the account's command template.
//!
//! Event URLs come from untrusted senders, so only `https` links to known
//! meeting hosts are opened. The template is split into argv with POSIX
//! quoting rules (`firefox -P "Work profile" {url}`), and `{url}` becomes
//! exactly one argument: no shell is involved.

use url::Url;

/// Build argv for `template` and `raw_url`. Adds `authuser=<email>` for
/// Google Meet links when the account email is known. `None` when the link
/// is not an `https` meeting link or the template does not parse.
pub fn command(template: &str, raw_url: &str, email: Option<&str>) -> Option<Vec<String>> {
    // Same host check as link extraction, on the same (WHATWG) parse.
    if !thyme_providers::ics::is_meeting_url(raw_url) {
        return None;
    }
    let mut url = Url::parse(raw_url).ok()?;
    if url.host_str() == Some("meet.google.com")
        && let Some(email) = email.filter(|e| e.contains('@'))
        && !url.query_pairs().any(|(k, _)| k == "authuser")
    {
        url.query_pairs_mut().append_pair("authuser", email);
    }
    let url = url.to_string();
    let mut argv: Vec<String> = Vec::new();
    let mut used = false;
    // A template that does not parse (unbalanced quotes) is refused.
    for tok in shlex::split(template)? {
        if tok.contains("{url}") {
            used = true;
            argv.push(tok.replace("{url}", &url));
        } else {
            argv.push(tok);
        }
    }
    if argv.is_empty() {
        return None;
    }
    if !used {
        argv.push(url);
    }
    Some(argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meet_gets_authuser() {
        let argv = command(
            "xdg-open {url}",
            "https://meet.google.com/abc-defg-hij",
            Some("me@example.com"),
        )
        .unwrap();
        assert_eq!(
            argv,
            vec![
                "xdg-open",
                "https://meet.google.com/abc-defg-hij?authuser=me%40example.com"
            ]
        );
    }

    #[test]
    fn other_hosts_are_untouched_and_url_stays_one_argument() {
        let argv = command(
            "firefox -P work {url}",
            "https://zoom.us/j/1?pwd=a b;rm",
            None,
        )
        .unwrap();
        assert_eq!(argv.len(), 4);
        assert!(argv[3].starts_with("https://zoom.us/j/1?pwd=a%20b;rm"));
    }

    #[test]
    fn quoted_template_arguments_stay_together() {
        // L10: a browser profile name with a space.
        let argv = command(
            r#"firefox -P "Work profile" {url}"#,
            "https://meet.google.com/x",
            None,
        )
        .unwrap();
        assert_eq!(
            argv,
            vec!["firefox", "-P", "Work profile", "https://meet.google.com/x"]
        );
        assert!(
            command(
                r#"firefox -P "Work {url}"#,
                "https://meet.google.com/x",
                None
            )
            .is_none(),
            "unbalanced quote"
        );
    }

    #[test]
    fn non_meeting_and_disguised_hosts_are_refused() {
        // L3: `\` is `/` to the URL parser, so the host is evil.example.
        assert!(command("xdg-open {url}", r"https://evil.example\.zoom.us/j/1", None).is_none());
        assert!(command("xdg-open {url}", "https://example.com/meeting", None).is_none());
    }

    #[test]
    fn non_https_is_refused() {
        assert!(command("xdg-open {url}", "javascript:alert(1)", None).is_none());
        assert!(command("xdg-open {url}", "file:///etc/passwd", None).is_none());
        assert!(command("xdg-open {url}", "http://meet.google.com/x", None).is_none());
    }

    #[test]
    fn template_without_placeholder_appends_url() {
        assert_eq!(
            command("xdg-open", "https://meet.jit.si/x", None).unwrap(),
            vec!["xdg-open", "https://meet.jit.si/x"]
        );
    }
}
