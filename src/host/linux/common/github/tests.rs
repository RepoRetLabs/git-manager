use super::clone_url::{anonymous_request, ANON_LOOKUP_TIMEOUT_SECS};
use super::{AnonymousSoup3Lookup, LibsecretTokenStore, Soup3Transport};
use crate::github::{
    github_oauth_secret_attributes, github_user_agent, AnonymousLookup, GitHubClient, GitHubError,
    ACCEPT_GITHUB_JSON, SECRET_ATTR_HOST, SECRET_ATTR_KIND, SECRET_ATTR_SERVICE,
    SECRET_HOST_GITHUB, SECRET_KIND_OAUTH, SECRET_SCHEMA_NAME, SECRET_SERVICE_GITHUB,
};
const FIXTURE_ACCESS: &str = "ghu_testaccesstokenfixture";

#[test]
fn t9_libsecret_attribute_map() {
    assert_eq!(SECRET_SCHEMA_NAME, "io.github.gitmanager.GitManager");
    assert_eq!(SECRET_SCHEMA_NAME, crate::identity::APP_ID);
    assert_eq!(SECRET_ATTR_SERVICE, "service");
    assert_eq!(SECRET_ATTR_HOST, "host");
    assert_eq!(SECRET_ATTR_KIND, "kind");
    assert_eq!(SECRET_SERVICE_GITHUB, "github");
    assert_eq!(SECRET_HOST_GITHUB, "github.com");
    assert_eq!(SECRET_KIND_OAUTH, "oauth");
    let attrs = github_oauth_secret_attributes();
    assert_eq!(attrs.len(), 3);
    assert_eq!(attrs.get("service"), Some(&"github"));
    assert_eq!(attrs.get("host"), Some(&"github.com"));
    assert_eq!(attrs.get("kind"), Some(&"oauth"));
    let debug = format!("{:?}", LibsecretTokenStore::new());
    assert!(!debug.contains(FIXTURE_ACCESS));
    assert!(!debug.contains("ghu_"));
    assert!(!debug.contains("ghr_"));
    assert!(!debug.contains("access_token"));
}

#[test]
fn t11_soup3_constructs_without_sending_empty_client_id_ok() {
    let _transport = Soup3Transport::new();
    let client = GitHubClient::new("");
    assert!(!client.is_configured());
    assert_eq!(client.client_id(), "");
    assert_eq!(
        github_user_agent(),
        format!(
            "{}/{} (+{})",
            crate::identity::BINARY,
            env!("CARGO_PKG_VERSION"),
            crate::identity::APP_ID
        )
    );
}

#[test]
fn anonymous_request_sends_no_credentials() {
    let msg = anonymous_request("https://api.github.com/repos/acme/app").expect("message");
    let headers = msg.request_headers().expect("headers");
    assert_eq!(headers.one("Authorization"), None, "no token header");
    assert_eq!(headers.one("Cookie"), None);
    assert_eq!(headers.one("Accept").as_deref(), Some(ACCEPT_GITHUB_JSON));
    assert_eq!(msg.method().as_deref(), Some("GET"));
    let production: std::sync::Arc<dyn AnonymousLookup + Send + Sync> =
        std::sync::Arc::new(AnonymousSoup3Lookup);
    let _ = production;
}

#[test]
fn anonymous_branch_ref_lookup_refuses_redirect() {
    use std::io::{Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    let redirect = format!("http://{address}/redirected");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut request = Vec::new();
        let mut byte = [0; 1];
        while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).expect("read") == 1 {
            request.push(byte[0]);
            assert!(request.len() < 8192, "oversized request");
        }
        write!(
            stream,
            "HTTP/1.1 302 Found\r\nLocation: {redirect}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .expect("redirect");
    });

    let result =
        AnonymousSoup3Lookup.get_anonymous_no_redirect(&format!("http://{address}/repos/acme/app"));
    assert!(
        matches!(&result, Ok(response) if response.status == 302),
        "branch-ref lookup must return the redirect response without following it: {result:?}"
    );
    server.join().expect("server");
}

#[test]
fn pull_route_lookup_times_out_on_a_stalled_server() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    // Accept, then never answer for longer than the test waits.
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        std::thread::sleep(std::time::Duration::from_secs(6));
        drop(stream);
    });
    let started = std::time::Instant::now();
    let result = super::clone_url::get_anonymous_within(
        &format!("http://127.0.0.1:{port}/repos/acme/app"),
        1,
    );
    let waited = started.elapsed();
    assert!(
        matches!(result, Err(GitHubError::Transport(_))),
        "a stalled server is a transport error: {result:?}"
    );
    assert!(
        waited < std::time::Duration::from_millis(2500),
        "gave up after the timeout: {waited:?}"
    );
}

#[test]
fn pull_route_lookup_timeout_is_five_seconds() {
    assert_eq!(ANON_LOOKUP_TIMEOUT_SECS, 5);
    let source = include_str!("clone_url.rs");
    assert!(
        source.contains("get_anonymous_within(url, ANON_LOOKUP_TIMEOUT_SECS)"),
        "production uses it"
    );
    assert!(
        source.contains("session.set_timeout(secs);"),
        "the session gets the timeout"
    );
}
