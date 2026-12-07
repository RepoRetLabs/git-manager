use super::*;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::VecDeque;

const FIXTURE_ACCESS: &str = "ghu_testaccesstokenfixture";
const FIXTURE_REFRESH: &str = "ghr_testrefreshtokenfixture";
const FIXTURE_DEVICE_CODE: &str = "device_code_fixture_secret";
const FIXTURE_USER_CODE: &str = "WDJB-MJHT";

struct RecordedPost {
    url: String,
    fields: Vec<(String, String)>,
}

struct RecordedGet {
    url: String,
    access_token: String,
}

struct RecordedJsonPost {
    url: String,
    access_token: String,
    body: String,
}

struct RecordedJsonPatch {
    url: String,
    access_token: String,
    body: String,
}

struct MockTransport {
    responses: RefCell<VecDeque<Result<TransportResponse, GitHubError>>>,
    posts: RefCell<Vec<RecordedPost>>,
    gets: RefCell<Vec<RecordedGet>>,
    json_posts: RefCell<Vec<RecordedJsonPost>>,
    json_patches: RefCell<Vec<RecordedJsonPatch>>,
}

impl MockTransport {
    fn script(responses: Vec<TransportResponse>) -> Self {
        Self {
            responses: RefCell::new(responses.into_iter().map(Ok).collect()),
            posts: RefCell::new(Vec::new()),
            gets: RefCell::new(Vec::new()),
            json_posts: RefCell::new(Vec::new()),
            json_patches: RefCell::new(Vec::new()),
        }
    }

    fn json(status: u16, body: &str) -> Self {
        Self::script(vec![TransportResponse {
            status,
            body: body.to_string(),
        }])
    }

    fn assert_no_client_secret(&self) {
        for post in self.posts.borrow().iter() {
            assert!(
                post.fields.iter().all(|(key, _)| key != "client_secret"),
                "client_secret must not be posted"
            );
        }
    }
}

impl GitHubTransport for MockTransport {
    fn post_form(
        &self,
        url: &str,
        fields: &[(&str, &str)],
    ) -> Result<TransportResponse, GitHubError> {
        self.posts.borrow_mut().push(RecordedPost {
            url: url.to_string(),
            fields: fields
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        });
        self.responses
            .borrow_mut()
            .pop_front()
            .unwrap_or(Err(GitHubError::Transport("no scripted response".into())))
    }

    fn get_bearer(&self, url: &str, access_token: &str) -> Result<TransportResponse, GitHubError> {
        self.gets.borrow_mut().push(RecordedGet {
            url: url.to_string(),
            access_token: access_token.to_string(),
        });
        self.responses
            .borrow_mut()
            .pop_front()
            .unwrap_or(Err(GitHubError::Transport("no scripted response".into())))
    }

    fn post_json_bearer(
        &self,
        url: &str,
        access_token: &str,
        body: &str,
    ) -> Result<TransportResponse, GitHubError> {
        self.json_posts.borrow_mut().push(RecordedJsonPost {
            url: url.to_string(),
            access_token: access_token.to_string(),
            body: body.to_string(),
        });
        self.responses
            .borrow_mut()
            .pop_front()
            .unwrap_or(Err(GitHubError::Transport("no scripted response".into())))
    }

    fn patch_json_bearer(
        &self,
        url: &str,
        access_token: &str,
        body: &str,
    ) -> Result<TransportResponse, GitHubError> {
        self.json_patches.borrow_mut().push(RecordedJsonPatch {
            url: url.to_string(),
            access_token: access_token.to_string(),
            body: body.to_string(),
        });
        self.responses
            .borrow_mut()
            .pop_front()
            .unwrap_or(Err(GitHubError::Transport("no scripted response".into())))
    }
}

fn device_code_json(verification_uri: &str) -> String {
    format!(
        r#"{{"user_code":"{FIXTURE_USER_CODE}","device_code":"{FIXTURE_DEVICE_CODE}","interval":5,"expires_in":900,"verification_uri":"{verification_uri}"}}"#
    )
}

fn token_success_json() -> String {
    format!(
        r#"{{"access_token":"{FIXTURE_ACCESS}","refresh_token":"{FIXTURE_REFRESH}","expires_in":28800,"refresh_token_expires_in":15811200,"token_type":"bearer"}}"#
    )
}

fn assert_tokens_redacted(debug: &str) {
    assert!(
        !debug.contains(FIXTURE_ACCESS),
        "access token leaked: {debug}"
    );
    assert!(
        !debug.contains(FIXTURE_REFRESH),
        "refresh token leaked: {debug}"
    );
    assert!(!debug.contains("ghu_"), "ghu_ leaked: {debug}");
    assert!(!debug.contains("ghr_"), "ghr_ leaked: {debug}");
}

#[test]
fn t1_parse_device_code_json() {
    let parsed = parse_device_code_response(&device_code_json(ALLOWED_VERIFICATION_URI))
        .expect("device code");
    assert_eq!(parsed.user_code, FIXTURE_USER_CODE);
    assert_eq!(parsed.device_code, FIXTURE_DEVICE_CODE);
    assert_eq!(parsed.interval, 5);
    assert_eq!(parsed.expires_in, 900);
    assert_eq!(parsed.verification_uri, ALLOWED_VERIFICATION_URI);
    let debug = format!("{parsed:?}");
    assert!(debug.contains(FIXTURE_USER_CODE));
    assert!(!debug.contains(FIXTURE_DEVICE_CODE));
}

#[test]
fn t1_device_code_missing_field_is_error() {
    let full: Value = serde_json::from_str(&device_code_json(ALLOWED_VERIFICATION_URI)).unwrap();
    for field in [
        "user_code",
        "device_code",
        "interval",
        "expires_in",
        "verification_uri",
    ] {
        let mut obj = full.clone();
        obj.as_object_mut().unwrap().remove(field);
        let err = parse_device_code_response(&obj.to_string()).expect_err(field);
        assert_eq!(err, GitHubError::MissingField(field));
    }
}

#[test]
fn t1_empty_client_id_is_constructable_but_request_errors() {
    let client = GitHubClient::new("");
    assert!(!client.is_configured());
    assert_eq!(GitHubClient::default().client_id(), "");
    let transport = MockTransport::json(200, &device_code_json(ALLOWED_VERIFICATION_URI));
    let err = client.request_device_code(&transport).unwrap_err();
    assert_eq!(err, GitHubError::EmptyClientId);
    assert!(transport.posts.borrow().is_empty());
}

#[test]
fn t2_verification_uri_allowlist() {
    let ok = parse_device_code_response(&device_code_json(ALLOWED_VERIFICATION_URI));
    assert!(ok.is_ok());

    let rejected = [
        "http://github.com/login/device",
        "https://github.com/login/device?foo=1",
        "https://github.com/login/device/extra",
        "https://github.com/login/device/",
        "https://github.com/login",
        "https://github.com/login/oauth/authorize",
        "https://evil.example/login/device",
    ];
    for uri in rejected {
        let err = parse_device_code_response(&device_code_json(uri)).expect_err(uri);
        assert_eq!(err, GitHubError::InvalidVerificationUri(uri.to_string()));
    }
}

#[test]
fn t3_poll_authorization_pending_continues() {
    let status = parse_poll_response(r#"{"error":"authorization_pending"}"#).unwrap();
    assert_eq!(status, PollStatus::Pending);
}

#[test]
fn t3_poll_slow_down_increases_wait() {
    let default = parse_poll_response(r#"{"error":"slow_down"}"#).unwrap();
    assert_eq!(
        default,
        PollStatus::SlowDown {
            extra_seconds: SLOW_DOWN_DEFAULT_EXTRA_SECONDS
        }
    );
    let with_interval = parse_poll_response(r#"{"error":"slow_down","interval":10}"#).unwrap();
    assert_eq!(with_interval, PollStatus::SlowDown { extra_seconds: 10 });
}

#[test]
fn t3_poll_errors_stop() {
    let cases = [
        (r#"{"error":"access_denied"}"#, PollStatus::Denied),
        (r#"{"error":"expired_token"}"#, PollStatus::Expired),
        (r#"{"error":"token_expired"}"#, PollStatus::Expired),
        (
            r#"{"error":"device_flow_disabled"}"#,
            PollStatus::DeviceFlowDisabled,
        ),
        (
            r#"{"error":"incorrect_device_code"}"#,
            PollStatus::IncorrectDeviceCode,
        ),
        (
            r#"{"error":"bad_verification_code"}"#,
            PollStatus::IncorrectDeviceCode,
        ),
    ];
    for (body, expected) in cases {
        assert_eq!(parse_poll_response(body).unwrap(), expected);
    }
}

#[test]
fn t4_poll_success_tokens() {
    let transport = MockTransport::json(200, &token_success_json());
    let client = GitHubClient::new(TEST_CLIENT_ID);
    let status = client
        .exchange_device_code(&transport, FIXTURE_DEVICE_CODE)
        .unwrap();
    transport.assert_no_client_secret();
    let posts = transport.posts.borrow();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].url, TOKEN_URL);
    assert_eq!(
        posts[0].fields,
        vec![
            ("client_id".into(), TEST_CLIENT_ID.into()),
            ("device_code".into(), FIXTURE_DEVICE_CODE.into()),
            ("grant_type".into(), DEVICE_CODE_GRANT_TYPE.into()),
        ]
    );
    drop(posts);

    let PollStatus::Success(tokens) = status else {
        panic!("expected success");
    };
    assert_eq!(tokens.access_token, FIXTURE_ACCESS);
    assert_eq!(tokens.refresh_token.as_deref(), Some(FIXTURE_REFRESH));
    assert_eq!(tokens.expires_in, Some(28800));
    assert_eq!(tokens.refresh_token_expires_in, Some(15_811_200));
    assert_eq!(tokens.token_type.as_deref(), Some("bearer"));
    assert_tokens_redacted(&format!("{tokens:?}"));
    assert_tokens_redacted(&format!("{tokens}"));
}

#[test]
fn t4_poll_success_optional_refresh() {
    let body = format!(r#"{{"access_token":"{FIXTURE_ACCESS}"}}"#);
    match parse_poll_response(&body).unwrap() {
        PollStatus::Success(tokens) => {
            assert_eq!(tokens.access_token, FIXTURE_ACCESS);
            assert_eq!(tokens.refresh_token, None);
            assert_eq!(tokens.expires_in, None);
        }
        other => panic!("expected success, got {other:?}"),
    }
}

#[test]
fn t5_get_user_200_login() {
    let transport = MockTransport::json(200, r#"{"login":"octocat","id":1}"#);
    let user = GitHubClient::new(TEST_CLIENT_ID)
        .get_user(&transport, FIXTURE_ACCESS)
        .unwrap();
    assert_eq!(user.login, "octocat");
    let gets = transport.gets.borrow();
    assert_eq!(gets.len(), 1);
    assert_eq!(gets[0].url, USER_URL);
    assert_eq!(gets[0].access_token, FIXTURE_ACCESS);
}

#[test]
fn t5_get_user_401_session_invalid() {
    let transport = MockTransport::json(401, r#"{"message":"Bad credentials"}"#);
    let err = get_user(&transport, FIXTURE_ACCESS).unwrap_err();
    assert_eq!(err, GitHubError::SessionInvalid);
}

#[test]
fn t6_refresh_success() {
    let new_access = "ghu_testaccesstokenfixtureNEW";
    let new_refresh = "ghr_testrefreshtokenfixtureNEW";
    let body = format!(
        r#"{{"access_token":"{new_access}","refresh_token":"{new_refresh}","expires_in":28800}}"#
    );
    let transport = MockTransport::json(200, &body);
    let tokens = GitHubClient::new(TEST_CLIENT_ID)
        .refresh_tokens(&transport, FIXTURE_REFRESH)
        .unwrap();
    transport.assert_no_client_secret();
    let posts = transport.posts.borrow();
    assert_eq!(posts[0].url, TOKEN_URL);
    assert_eq!(
        posts[0].fields,
        vec![
            ("grant_type".into(), REFRESH_GRANT_TYPE.into()),
            ("client_id".into(), TEST_CLIENT_ID.into()),
            ("refresh_token".into(), FIXTURE_REFRESH.into()),
        ]
    );
    drop(posts);
    assert_eq!(tokens.access_token, new_access);
    assert_eq!(tokens.refresh_token.as_deref(), Some(new_refresh));
    assert_eq!(tokens.expires_in, Some(28800));
    let debug = format!("{tokens:?}");
    assert!(!debug.contains(new_access));
    assert!(!debug.contains(new_refresh));
    assert!(!debug.contains("ghu_"));
    assert!(!debug.contains("ghr_"));
}

#[test]
fn t6_bad_refresh_token_errors() {
    let err = parse_refresh_response(r#"{"error":"bad_refresh_token"}"#).unwrap_err();
    assert_eq!(err, GitHubError::BadRefreshToken);
    let transport = MockTransport::json(400, r#"{"error":"bad_refresh_token"}"#);
    let posted = refresh_tokens(&transport, TEST_CLIENT_ID, FIXTURE_REFRESH).unwrap_err();
    assert_eq!(posted, GitHubError::BadRefreshToken);
    transport.assert_no_client_secret();
}

#[test]
fn t7_memory_token_store_save_load_delete() {
    let mut store = MemoryTokenStore::new();
    assert_eq!(store.load().unwrap(), None);
    let tokens = TokenSet {
        access_token: FIXTURE_ACCESS.into(),
        refresh_token: Some(FIXTURE_REFRESH.into()),
        expires_in: Some(60),
        refresh_token_expires_in: None,
        token_type: Some("bearer".into()),
        access_expires_at: None,
        refresh_expires_at: None,
    };
    store.save(&tokens).unwrap();
    assert_eq!(store.load().unwrap().as_ref(), Some(&tokens));
    store.delete().unwrap();
    assert_eq!(store.load().unwrap(), None);
    store.delete().unwrap();
}

#[test]
fn t8_token_set_debug_redacts_ghu_ghr() {
    let tokens = TokenSet {
        access_token: FIXTURE_ACCESS.into(),
        refresh_token: Some(FIXTURE_REFRESH.into()),
        expires_in: Some(28800),
        refresh_token_expires_in: Some(15_811_200),
        token_type: Some("bearer".into()),
        access_expires_at: None,
        refresh_expires_at: None,
    };
    let debug = format!("{tokens:?}");
    let display = format!("{tokens}");
    assert_tokens_redacted(&debug);
    assert_tokens_redacted(&display);
    assert!(debug.contains("[redacted]"));
    assert!(display.contains("[redacted]"));
    let success = PollStatus::Success(tokens.clone());
    assert_tokens_redacted(&format!("{success:?}"));
    let mut stored = MemoryTokenStore::new();
    stored.save(&tokens).unwrap();
    assert_tokens_redacted(&format!("{stored:?}"));
}

#[test]
fn request_device_code_posts_client_id_only() {
    let transport = MockTransport::json(200, &device_code_json(ALLOWED_VERIFICATION_URI));
    let parsed = request_device_code(&transport, TEST_CLIENT_ID).unwrap();
    assert_eq!(parsed.user_code, FIXTURE_USER_CODE);
    transport.assert_no_client_secret();
    let posts = transport.posts.borrow();
    assert_eq!(posts[0].url, DEVICE_CODE_URL);
    assert_eq!(
        posts[0].fields,
        vec![
            ("client_id".into(), TEST_CLIENT_ID.into()),
            (
                "scope".into(),
                crate::github::oauth::DEVICE_FLOW_SCOPE.into()
            ),
        ]
    );
}

#[test]
fn sign_in_dialog_code_block_has_copy() {
    let src = include_str!("../app/window/github_auth.rs");
    assert!(src.contains("fn github_device_code_row"));
    assert!(src.contains("github_device_code_copy_icon"));
    assert_eq!(github_device_code_copy_icon(), "edit-copy-symbolic");
    assert!(src.contains("github-sign-code"));
    assert!(src.contains("github-sign-copy"));
    assert!(src.contains("GITHUB_CATALOG_SPLIT_WIDTH"));
    assert!(src.contains("GITHUB_CATALOG_DIALOG_HEIGHT"));
    assert!(src.contains("github-symbolic"));
    assert!(src.contains("StackTransitionType::Crossfade"));
    assert!(src.contains("interpolate_size(false)"));
    assert!(src.contains("present_github_catalog_in"));
    assert!(src.contains("github_reveal_catalog_after_warmup"));
    let css = include_str!("../../data/theme-selector.css");
    assert!(css.contains(".github-sign-code {"));
    assert!(css.contains(".github-sign-code-text"));
    assert!(css.contains(".github-sign-copy.copied"));
}

#[test]
fn baked_client_id_ships_when_the_build_option_is_empty() {
    assert_eq!(BAKED_GITHUB_CLIENT_ID, "Ov23liRGb8Rk9DSLDwQY");
    assert!(BAKED_GITHUB_CLIENT_ID.len() >= 16);
    assert_eq!(client_id_from_build(None), BAKED_GITHUB_CLIENT_ID);
    assert_eq!(client_id_from_build(Some("")), BAKED_GITHUB_CLIENT_ID);
    assert_eq!(client_id_from_build(Some("  ")), BAKED_GITHUB_CLIENT_ID);
    assert_eq!(client_id_from_build(Some("Iv1.packager")), "Iv1.packager");
    assert!(!compile_time_client_id().is_empty());
    assert_eq!(compile_time_client_id(), BAKED_GITHUB_CLIENT_ID);
}

#[test]
fn effective_client_id_prefers_build_then_saved() {
    assert_eq!(resolve_client_id("Iv1.build", "Iv1.saved"), "Iv1.build");
    assert_eq!(resolve_client_id("", "Iv1.saved"), "Iv1.saved");
    assert_eq!(resolve_client_id("  ", " Iv1.saved "), "Iv1.saved");
    assert_eq!(resolve_client_id("", "  "), "");
    assert_eq!(
        crate::host::linux::common::github::effective_client_id(None),
        compile_time_client_id()
    );
    assert_eq!(
        crate::settings::normalize_github_client_id("  Iv1.abc  ").unwrap(),
        "Iv1.abc"
    );
}

#[test]
fn t12_account_chrome_signed_out_and_signed_in() {
    assert_eq!(account_chrome(""), AccountChrome::SignedOut);
    assert_eq!(account_chrome("   "), AccountChrome::SignedOut);
    assert_eq!(account_chrome("\t\n"), AccountChrome::SignedOut);
    assert_eq!(
        account_chrome("octocat"),
        AccountChrome::SignedIn {
            login: "octocat".into()
        }
    );
    assert_eq!(
        account_chrome("  octocat  "),
        AccountChrome::SignedIn {
            login: "octocat".into()
        }
    );
    assert_eq!(AccountChrome::SIGN_IN_LABEL, "Sign in with GitHub");
    assert_eq!(
        AccountChrome::SIGN_IN_OPTIONAL_LABEL,
        "Sign in with GitHub (optional)"
    );
    assert_eq!(
        github_cover_sign_in_label(true),
        AccountChrome::SIGN_IN_LABEL
    );
    assert_eq!(
        github_cover_sign_in_label(false),
        AccountChrome::SIGN_IN_OPTIONAL_LABEL
    );
    assert!(github_cover_sign_in_suggested(true));
    assert!(!github_cover_sign_in_suggested(false));
    assert!(github_cover_sign_in_visible(true));
    assert!(!github_cover_sign_in_visible(false));
    assert!(github_open_from_github_visible(true, true));
    assert!(!github_open_from_github_visible(false, true));
    assert!(!github_open_from_github_visible(true, false));
    assert!(!github_open_from_github_visible(false, false));
    assert_eq!(AccountChrome::SIGN_OUT_LABEL, "Sign out");
    assert_eq!(AccountChrome::CATALOG_LABEL, "Repository Center…");
    assert_eq!(AccountChrome::CENTER_LABEL, "Center");
    assert_eq!(AccountChrome::GITHUB_CENTER, "Repository Center");
    assert_eq!(
        AccountChrome::GITHUB_SESSION_INVALID_TOAST,
        "GitHub session is invalid. Sign out and Sign in again."
    );
    assert_eq!(AccountChrome::GITHUB_FIX_SIGN_IN, "Fix sign-in");
    assert_eq!(
        AccountChrome::GITHUB_FIX_SIGN_IN_HEADING,
        "Sign out and sign in"
    );
    assert_eq!(
        AccountChrome::GITHUB_FIX_SIGN_IN_CONFIRM,
        "Sign out and sign in"
    );
    assert_eq!(
        AccountChrome::REPOSITORY_MANAGEMENT,
        "Repository Management"
    );
    assert_eq!(
        AccountChrome::signed_in_label("octocat"),
        "Signed in as octocat"
    );
    match account_chrome("octocat") {
        AccountChrome::SignedIn { login } => {
            assert_eq!(
                AccountChrome::signed_in_label(&login),
                "Signed in as octocat"
            );
        }
        AccountChrome::SignedOut => panic!("expected signed in"),
    }
}

#[test]
fn github_noreply_identity_from_login() {
    assert_eq!(
        github_noreply_identity("octocat"),
        Some(("octocat".into(), "octocat@users.noreply.github.com".into()))
    );
    assert!(github_noreply_identity("").is_none());
    assert!(github_noreply_identity("  ").is_none());
}

#[test]
fn t13_sign_out_session_clears_store_and_login() {
    let mut store = MemoryTokenStore::new();
    store
        .save(&TokenSet {
            access_token: FIXTURE_ACCESS.into(),
            refresh_token: Some(FIXTURE_REFRESH.into()),
            expires_in: Some(60),
            refresh_token_expires_in: None,
            token_type: Some("bearer".into()),
            access_expires_at: None,
            refresh_expires_at: None,
        })
        .unwrap();
    assert!(store.load().unwrap().is_some());
    crate::host::linux::common::github::sign_out_session(&mut store, None).unwrap();
    assert_eq!(store.load().unwrap(), None);
    assert_eq!(crate::settings::load_github_login(None), "");
}

#[test]
fn sign_out_session_with_no_settings_clears_the_token() {
    let mut store = MemoryTokenStore::new();
    store
        .save(&TokenSet {
            access_token: FIXTURE_ACCESS.into(),
            refresh_token: Some(FIXTURE_REFRESH.into()),
            expires_in: Some(60),
            refresh_token_expires_in: None,
            token_type: Some("bearer".into()),
            access_expires_at: None,
            refresh_expires_at: None,
        })
        .unwrap();
    assert!(store.load().unwrap().is_some());
    crate::host::linux::common::github::sign_out_session(&mut store, None).unwrap();
    assert_eq!(store.load().unwrap(), None);
}

#[test]
fn t14_verification_uri_to_open_allowlist_only() {
    // Window code must open the browser only after this helper returns Ok.
    // This test does not open a socket.
    assert_eq!(
        verification_uri_to_open(ALLOWED_VERIFICATION_URI),
        Ok(ALLOWED_VERIFICATION_URI)
    );
    let rejected = [
        "http://github.com/login/device",
        "https://github.com/login/device?foo=1",
        "https://github.com/login/device/extra",
        "https://github.com/login/device/",
        "https://evil.example/login/device",
        "https://github.com.evil/login/device",
    ];
    for uri in rejected {
        let err = verification_uri_to_open(uri).expect_err(uri);
        assert_eq!(err, GitHubError::InvalidVerificationUri(uri.to_string()));
    }
}

#[test]
fn t13_github_home_signed_out_cta() {
    let home = github_home_copy("", None);
    let GitHubHomeCopy::SignedOut {
        title,
        description,
        action,
    } = home
    else {
        panic!("expected signed out");
    };
    assert_eq!(action, AccountChrome::SIGN_IN_LABEL);
    assert_eq!(title, AccountChrome::SIGN_IN_LABEL);
    assert!(!looks_like_oauth_token(&title));
    assert!(!looks_like_oauth_token(&description));
    assert!(!looks_like_oauth_token(&action));
    assert_eq!(github_home_copy("   ", None), github_home_copy("", None));
    assert!(!github_mode_enter_uses_transport());
}

#[test]
fn t14_github_home_signed_in_and_remote_parse() {
    let repo = GithubRepoRef {
        owner: "octo".into(),
        name: "git-manager".into(),
    };
    let GitHubHomeCopy::SignedIn { title, description } = github_home_copy("octocat", Some(&repo))
    else {
        panic!("expected signed in");
    };
    assert_eq!(title, "Signed in as octocat");
    assert!(description.contains("octo/git-manager"));
    let GitHubHomeCopy::SignedIn { description, .. } = github_home_copy("octocat", None) else {
        panic!("expected signed in without remote");
    };
    assert!(description.contains("no github.com remote"));
    assert_eq!(
        parse_github_repo_url("https://github.com/foo/bar.git"),
        Some(GithubRepoRef {
            owner: "foo".into(),
            name: "bar".into()
        })
    );
    assert_eq!(
        parse_github_repo_url("git@github.com:foo/bar.git"),
        parse_github_repo_url("https://github.com/foo/bar")
    );
    assert_eq!(
        parse_github_repo_url("ssh://git@github.com/foo/bar.git")
            .as_ref()
            .map(GithubRepoRef::slug)
            .as_deref(),
        Some("foo/bar")
    );
    assert_eq!(parse_github_repo_url("https://gitlab.com/foo/bar"), None);
    assert_eq!(
        parse_github_repo_url("https://github.com.evil/foo/bar"),
        None
    );
    assert_eq!(
        parse_github_repo_url("https://gist.github.com/foo/bar"),
        None
    );
    let remotes = [
        ("origin", "https://github.com/acme/app.git"),
        ("other", "https://gitlab.com/acme/app.git"),
    ];
    assert_eq!(
        github_repo_from_remotes(remotes, Some("origin")).map(|r| r.slug()),
        Some("acme/app".into())
    );
    let file_origin = [
        ("origin", "file:///tmp/nope"),
        ("github", "git@github.com:acme/app.git"),
    ];
    assert_eq!(
        github_repo_from_remotes(file_origin, Some("origin")).map(|r| r.slug()),
        Some("acme/app".into())
    );
}

#[test]
fn t15_github_mode_enter_does_not_use_transport() {
    assert!(!github_mode_enter_uses_transport());
    let _ = github_home_copy("octocat", None);
    let _ = parse_github_repo_url("https://github.com/foo/bar");
}

fn sample_repo() -> GithubRepoRef {
    GithubRepoRef {
        owner: "acme".into(),
        name: "app".into(),
    }
}

#[test]
fn t1_github_repo_page_url() {
    assert_eq!(
        github_repo_page_url(&sample_repo()).unwrap(),
        "https://github.com/acme/app"
    );
    assert!(!github_repo_page_url(&sample_repo()).unwrap().ends_with('/'));
    assert!(!github_repo_page_url(&sample_repo())
        .unwrap()
        .contains(".git"));
}

#[test]
fn t2_github_compare_url_encodes_branch_names() {
    assert_eq!(
        github_compare_url(&sample_repo(), "main", "topic").unwrap(),
        "https://github.com/acme/app/compare/main...topic"
    );
    assert_eq!(
        github_compare_url(&sample_repo(), "main", "feat/x").unwrap(),
        "https://github.com/acme/app/compare/main...feat%2Fx"
    );
    assert!(github_compare_url(&sample_repo(), "", "topic").is_err());
    assert!(github_compare_url(&sample_repo(), "main", "  ").is_err());
}

#[test]
fn t3_github_new_pull_request_url_adds_expand() {
    let compare = github_compare_url(&sample_repo(), "main", "topic").unwrap();
    assert_eq!(
        github_new_pull_request_url(&sample_repo(), "main", "topic").unwrap(),
        format!("{compare}?expand=1")
    );
}

#[test]
fn t4_github_browser_uri_allowlist() {
    let repo = sample_repo();
    let page = github_repo_page_url(&repo).unwrap();
    let compare = github_compare_url(&repo, "main", "topic").unwrap();
    let pr = github_new_pull_request_url(&repo, "main", "topic").unwrap();
    assert_eq!(github_browser_uri_to_open(&page, &repo).unwrap(), page);
    assert_eq!(
        github_browser_uri_to_open(&compare, &repo).unwrap(),
        compare
    );
    assert_eq!(github_browser_uri_to_open(&pr, &repo).unwrap(), pr);
    let rejected = [
        "http://github.com/acme/app",
        "https://evil.example/acme/app",
        "https://github.com/other/app",
        "https://github.com/acme/app/",
        "https://github.com/acme/app?foo=1",
        "https://github.com/acme/app/compare/main...topic?foo=1",
        "https://github.com/acme/app/issues",
        "https://github.com/acme/app/compare/main",
    ];
    for uri in rejected {
        assert!(github_browser_uri_to_open(uri, &repo).is_err(), "{uri}");
    }
}

#[test]
fn t5_github_browser_chrome_hides_without_ref_or_branch() {
    let repo = sample_repo();
    assert_eq!(
        github_browser_chrome(Some(&repo), Some("main"), Some("topic")),
        GithubBrowserChrome {
            show_open: true,
            show_compare: true,
            show_new_pr: true,
        }
    );
    assert_eq!(
        github_browser_chrome(None, Some("main"), Some("topic")),
        GithubBrowserChrome {
            show_open: false,
            show_compare: false,
            show_new_pr: false,
        }
    );
    assert!(!github_browser_chrome(Some(&repo), None, Some("topic")).show_compare);
    assert!(github_browser_chrome(Some(&repo), Some("main"), Some("")).show_open);
    assert!(!github_browser_chrome(Some(&repo), Some("main"), Some("")).show_compare);
    assert!(github_compare_url(&repo, "main", "").is_err());
}

#[test]
fn t6_browser_helpers_do_not_use_transport() {
    assert!(!github_mode_enter_uses_transport());
    let repo = sample_repo();
    let _ = github_repo_page_url(&repo);
    let _ = github_compare_url(&repo, "main", "topic");
    let _ = github_new_pull_request_url(&repo, "main", "topic");
    let _ = github_browser_chrome(Some(&repo), Some("main"), Some("topic"));
    let _ = github_home_copy("", Some(&repo));
    let _ = github_home_copy("octocat", Some(&repo));
}

#[test]
fn t7_signed_out_with_remote_shows_open_compare() {
    let repo = sample_repo();
    let chrome = github_browser_chrome(Some(&repo), Some("main"), Some("topic"));
    assert!(chrome.show_open);
    assert!(chrome.show_compare);
    assert!(matches!(
        github_home_copy("", Some(&repo)),
        GitHubHomeCopy::SignedOut { .. }
    ));
    let none = github_browser_chrome(None, Some("main"), Some("topic"));
    assert!(!none.show_open);
    assert!(!none.show_compare);
    assert!(!none.show_new_pr);
}

fn sample_repos_json() -> &'static str {
    r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false},{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]"#
}

#[test]
fn t8_parse_user_repos_requires_fields() {
    let repos = parse_user_repos(sample_repos_json()).expect("repos");
    assert_eq!(repos.len(), 2);
    assert_eq!(repos[0].slug(), "acme/app");
    assert!(!repos[0].private);
    assert!(!repos[0].can_push);
    assert_eq!(
        github_clone_url_to_fetch(&repos[0]).unwrap(),
        "https://github.com/acme/app.git"
    );
    assert!(repos[1].private);
    assert!(parse_user_repos(r#"[{"owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#).is_err());
    assert!(parse_user_repos(
        r#"[{"name":"app","clone_url":"https://github.com/acme/app.git","private":false}]"#
    )
    .is_err());
    let synthesized =
        parse_user_repos(r#"[{"name":"app","owner":{"login":"acme"},"private":false}]"#)
            .expect("clone_url synthesized");
    assert_eq!(synthesized[0].clone_url, "https://github.com/acme/app.git");
    assert!(parse_user_repos(
        r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git"}]"#
    )
    .is_err());
    assert!(parse_user_repos(r#"{"name":"app"}"#).is_err());
    assert!(parse_user_repos(r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://evil.example/acme/app.git","private":false}]"#).is_err());
    assert!(parse_user_repos(r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/other/app.git","private":false}]"#).is_err());
    let transport = MockTransport::json(200, sample_repos_json());
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert_eq!(listed.len(), 2);
    let gets = transport.gets.borrow();
    assert_eq!(gets[0].url, USER_REPOS_URL);
    assert_eq!(gets[0].access_token, "ghu_test");
}

#[test]
fn t10_clone_is_explicit_confirm() {
    assert!(github_clone_is_allowed(GithubNetworkReason::UserConfirm));
    assert!(!github_clone_is_allowed(GithubNetworkReason::UserRefresh));
    assert!(!github_clone_is_allowed(GithubNetworkReason::OpenRepo));
    assert!(!github_clone_is_allowed(GithubNetworkReason::Timer));
    assert!(!github_clone_is_allowed(GithubNetworkReason::ModeEnter));
    assert!(github_list_repos_is_allowed(
        GithubNetworkReason::UserRefresh
    ));
    assert!(github_refresh_missing_repo_is_allowed(
        GithubNetworkReason::UserRefresh
    ));
    assert!(github_refresh_missing_repo_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_refresh_missing_repo_is_allowed(
        GithubNetworkReason::SignIn
    ));
    assert!(!github_refresh_missing_repo_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_refresh_missing_repo_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_refresh_missing_repo_is_allowed(
        GithubNetworkReason::OpenRepo
    ));
    assert!(!github_list_repos_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_list_repos_is_allowed(GithubNetworkReason::OpenRepo));
    assert!(!github_mode_enter_uses_transport());
}

fn picker_remote(owner: &str, name: &str) -> GithubRemoteRepo {
    GithubRemoteRepo::new(
        owner,
        name,
        format!("https://github.com/{owner}/{name}.git"),
        false,
    )
}

fn picker_local(owner: &str, name: &str) -> GithubRepoRef {
    GithubRepoRef {
        owner: owner.into(),
        name: name.into(),
    }
}

#[test]
fn t1_picker_badge_matches_slug_case_insensitive() {
    let remotes = [picker_remote("acme", "app")];
    let local = picker_local("Acme", "App");
    assert!(github_picker_badge(Some(&local), &remotes));
    let from_ssh =
        github_repo_from_remotes([("origin", "git@github.com:acme/app.git")], Some("origin"));
    assert!(github_picker_badge(from_ssh.as_ref(), &remotes));
}

#[test]
fn t2_picker_badge_false_when_slug_not_in_list() {
    let remotes = [picker_remote("acme", "app")];
    let local = picker_local("other", "app");
    assert!(!github_picker_badge(Some(&local), &remotes));
}

#[test]
fn t3_picker_badge_ignores_folder_basename() {
    let remotes = [picker_remote("acme", "app")];
    assert!(!github_picker_badge(None, &remotes));
}

#[test]
fn t4_picker_uncloned_omits_cloned_slug() {
    let remotes = [picker_remote("acme", "app"), picker_remote("acme", "lib")];
    let local = picker_local("acme", "app");
    let uncloned = github_picker_uncloned(&remotes, std::slice::from_ref(&local));
    assert_eq!(uncloned.len(), 1);
    assert_eq!(uncloned[0].slug(), "acme/lib");
    assert!(github_picker_badge(Some(&local), &remotes));
}

#[test]
fn t4_picker_lists_private_repo_not_cloned_locally() {
    let mut secret = picker_remote("acme", "secret");
    secret.private = true;
    let remotes = [picker_remote("acme", "app"), secret.clone()];
    let local = picker_local("acme", "app");
    assert!(!github_picker_is_cloned(
        &secret,
        std::slice::from_ref(&local)
    ));
    let uncloned = github_picker_uncloned(&remotes, std::slice::from_ref(&local));
    assert!(uncloned
        .iter()
        .any(|repo| repo.slug() == "acme/secret" && repo.private));
    assert!(github_picker_badge(
        Some(&picker_local("acme", "secret")),
        &remotes
    ));
}

#[test]
fn t5_picker_two_locals_same_slug() {
    let remotes = [picker_remote("acme", "app"), picker_remote("acme", "other")];
    let a = picker_local("acme", "app");
    let b = picker_local("acme", "app");
    assert!(github_picker_badge(Some(&a), &remotes));
    assert!(github_picker_badge(Some(&b), &remotes));
    let uncloned = github_picker_uncloned(&remotes, &[a, b]);
    assert_eq!(uncloned.len(), 1);
    assert_eq!(uncloned[0].slug(), "acme/other");
}

#[test]
fn t6_picker_empty_remote_list() {
    let local = picker_local("acme", "app");
    assert!(!github_picker_badge(Some(&local), &[]));
    assert!(github_picker_uncloned(&[], &[local]).is_empty());
}

#[test]
fn t7_picker_partition_does_not_mutate_inputs() {
    let remotes = vec![picker_remote("acme", "app")];
    let before = remotes.clone();
    let local = picker_local("acme", "app");
    let _ = github_picker_badge(Some(&local), &remotes);
    let _ = github_picker_uncloned(&remotes, std::slice::from_ref(&local));
    assert_eq!(remotes, before);
}

#[test]
fn t8_picker_open_does_not_use_transport() {
    assert!(!github_picker_open_uses_transport());
    assert!(!github_list_repos_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
    assert!(!github_clone_is_allowed(GithubNetworkReason::PickerOpen));
    assert!(!github_list_repos_is_allowed(GithubNetworkReason::Timer));
    assert!(github_list_repos_is_allowed(
        GithubNetworkReason::UserRefresh
    ));
    assert!(github_list_repos_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(github_clone_is_allowed(GithubNetworkReason::UserConfirm));
}

#[test]
fn listed_push_permission_follows_the_repo_payload() {
    let json = r#"[{"name":"app","owner":{"login":"acme"},"private":false,"clone_url":"https://github.com/acme/app.git","permissions":{"admin":false,"push":true,"pull":true}},{"name":"notes","owner":{"login":"acme"},"private":false,"clone_url":"https://github.com/acme/notes.git","permissions":{"admin":false,"push":false,"pull":true}},{"name":"org","owner":{"login":"acme"},"private":true,"clone_url":"https://github.com/acme/org.git","viewerPermission":"MAINTAIN"}]"#;
    let listed = parse_user_repos(json).expect("parse");
    assert!(listed[0].can_push);
    assert!(!listed[1].can_push);
    assert!(listed[2].can_push);
    assert!(!parse_user_repos(
        r#"[{"name":"app","owner":{"login":"acme"},"private":false,"clone_url":"https://github.com/acme/app.git","viewerPermission":"READ"}]"#
    )
    .unwrap()[0]
        .can_push);
}

#[test]
fn github_iso8601_to_unix_epoch_and_list_field() {
    assert_eq!(github_iso8601_to_unix("1970-01-01T00:00:00Z"), Some(0));
    assert!(github_iso8601_to_unix("not-a-date").is_none());
    let json = r#"[{"name":"app","owner":{"login":"acme"},"private":false,"clone_url":"https://github.com/acme/app.git","pushed_at":"1970-01-01T00:00:00Z"}]"#;
    let listed = parse_user_repos(json).expect("parse");
    assert_eq!(listed[0].pushed_at_unix, Some(0));
}

#[test]
fn t1_user_repos_url_asks_visibility_all() {
    assert!(USER_REPOS_URL.contains("visibility=all"));
    assert!(USER_REPOS_URL.contains("affiliation=owner,collaborator,organization_member"));
    assert!(!USER_REPOS_URL.contains("type="));
    assert_eq!(github_user_repos_page_url(1), USER_REPOS_URL);
    assert!(github_user_repos_page_url(2).ends_with("&page=2"));
    assert!(!github_user_repos_page_url(2).contains("type="));
    assert!(USER_REPOS_PRIVATE_URL.contains("visibility=private"));
    assert!(!USER_REPOS_PRIVATE_URL.contains("type="));
    assert!(!USER_INSTALLATIONS_URL.contains("type="));
    assert_eq!(
        github_user_repos_private_page_url(1),
        USER_REPOS_PRIVATE_URL
    );
    assert_eq!(
        github_installation_repos_page_url(42, 1).unwrap(),
        "https://api.github.com/user/installations/42/repositories?per_page=100"
    );
    assert!(github_installation_repos_page_url(0, 1).is_err());
    assert!(!github_installation_repos_page_url(42, 1)
        .unwrap()
        .contains("access_tokens"));
    assert_eq!(GRAPHQL_URL, "https://api.github.com/graphql");
    assert!(!GRAPHQL_URL.contains("access_tokens"));
    let graphql_body = github_viewer_private_repos_body(None);
    assert!(graphql_body.contains("privacy:PRIVATE"));
    assert!(graphql_body.contains("ownerAffiliations"));
    assert!(!graphql_body.contains("access_tokens"));
    assert_eq!(
        github_account_setup_uri_to_open(GITHUB_SETTINGS_APPS_URL).unwrap(),
        GITHUB_SETTINGS_APPS_URL
    );
    assert!(!GITHUB_SETTINGS_APPS_URL.contains("access_tokens"));
}

#[test]
fn t_list_merges_private_from_visibility_private() {
    let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"[{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
        ]);
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert!(listed
        .iter()
        .any(|repo| repo.slug() == "acme/app" && !repo.private));
    assert!(listed
        .iter()
        .any(|repo| repo.slug() == "acme/secret" && repo.private));
    let gets = transport.gets.borrow();
    assert_eq!(gets[0].url, USER_REPOS_URL);
    assert_eq!(gets[1].url, USER_REPOS_PRIVATE_URL);
    assert!(gets.iter().all(|get| !get.url.contains("access_tokens")));
}

#[test]
fn t_list_merges_private_from_installation_repos() {
    let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":1,"installations":[{"id":42,"suspended_at":null}]}"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":1,"repositories":[{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]}"#.into(),
            },
        ]);
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert_eq!(listed.len(), 2);
    assert!(listed
        .iter()
        .any(|repo| repo.slug() == "acme/secret" && repo.private));
    let gets = transport.gets.borrow();
    assert_eq!(
        gets[3].url,
        "https://api.github.com/user/installations/42/repositories?per_page=100"
    );
    assert!(gets.iter().all(|get| !get.url.contains("access_tokens")));
    assert!(transport
        .json_posts
        .borrow()
        .iter()
        .all(|post| post.url == GRAPHQL_URL && !post.url.contains("access_tokens")));
}

#[test]
fn t_list_keeps_user_repos_when_installations_fail() {
    let transport = MockTransport::json(
        200,
        r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#,
    );
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].slug(), "acme/app");
    assert!(!listed[0].private);
}

#[test]
fn t_parse_installation_ids_skips_suspended() {
    let ids = parse_user_installation_ids(
            r#"{"total_count":3,"installations":[{"id":1,"suspended_at":null},{"id":2,"suspended_at":"2026-01-01T00:00:00Z"},{"id":0}]}"#,
        )
        .expect("ids");
    assert_eq!(ids, vec![1]);
    assert!(parse_user_installation_ids("{}").is_err());
    assert!(parse_user_installation_ids("[]").is_err());
}

#[test]
fn t_parse_installation_repos_skips_bad_keeps_private() {
    let repos = parse_installation_repos(
            r#"{"total_count":2,"repositories":[{"name":"bad","owner":{"login":"acme"},"clone_url":"https://evil.example/acme/bad.git","private":true},{"name":"secret","owner":{"login":"acme"},"private":true}]}"#,
        )
        .expect("repos");
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].slug(), "acme/secret");
    assert!(repos[0].private);
    assert_eq!(
        github_clone_url_to_fetch(&repos[0]).unwrap(),
        "https://github.com/acme/secret.git"
    );
    assert!(parse_installation_repos("[]").is_err());
    assert!(parse_installation_repos(r#"{"repositories":[]}"#)
        .unwrap()
        .is_empty());
}

#[test]
fn t_list_keeps_private_when_clone_url_omitted() {
    let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false},{"name":"secret","owner":{"login":"acme"},"private":true}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
        ]);
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert!(listed
        .iter()
        .any(|repo| repo.slug() == "acme/app" && !repo.private));
    assert!(listed.iter().any(|repo| {
        repo.slug() == "acme/secret"
            && repo.private
            && repo.clone_url == "https://github.com/acme/secret.git"
    }));
}

#[test]
fn t_list_synthesizes_https_from_ssh_clone_url() {
    let repos = parse_user_repos(
            r#"[{"name":"secret","owner":{"login":"Acme"},"clone_url":"git@github.com:acme/secret.git","private":true}]"#,
        )
        .expect("ssh");
    assert_eq!(repos[0].slug(), "Acme/secret");
    assert_eq!(repos[0].clone_url, "https://github.com/Acme/secret.git");
    assert!(repos[0].private);
    let vis =
        parse_user_repos(r#"[{"name":"secret","owner":{"login":"acme"},"visibility":"private"}]"#)
            .expect("visibility");
    assert!(vis[0].private);
}

#[test]
fn t_list_merges_private_from_graphql() {
    let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"data":{"viewer":{"repositories":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[{"name":"secret","isPrivate":true,"owner":{"login":"acme"}}]}}}}"#.into(),
            },
        ]);
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert_eq!(listed.len(), 2);
    assert!(listed
        .iter()
        .any(|repo| repo.slug() == "acme/secret" && repo.private));
    let posts = transport.json_posts.borrow();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].url, GRAPHQL_URL);
    assert_eq!(posts[0].access_token, "ghu_test");
    assert!(posts[0].body.contains("privacy:PRIVATE"));
    assert!(posts.iter().all(|post| !post.url.contains("access_tokens")));
}

#[test]
fn t_graphql_errors_fail_open() {
    let (repos, next) = parse_viewer_private_repos(
            r#"{"data":{"viewer":{"repositories":{"pageInfo":{"hasNextPage":true,"endCursor":"cursor1"},"nodes":[null,{"name":"secret","isPrivate":true,"owner":{"login":"acme"}},{"name":"bad"}]}}}}"#,
        )
        .expect("nodes");
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].slug(), "acme/secret");
    assert_eq!(next.as_deref(), Some("cursor1"));
    assert!(parse_viewer_private_repos(
        r#"{"errors":[{"message":"Resource not accessible by integration"}]}"#
    )
    .is_err());
    let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"errors":[{"message":"Resource not accessible by integration"}]}"#.into(),
            },
        ]);
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].slug(), "acme/app");
}

#[test]
fn t_private_list_hint_install_vs_grant() {
    let public = GithubRepoList {
        repos: vec![picker_remote("acme", "app")],
        installation_count: 0,
    };
    assert_eq!(
        github_private_list_hint(&public),
        Some(GithubPrivateListHint::InstallApp)
    );
    assert_eq!(
        github_private_list_hint_text(GithubPrivateListHint::InstallApp),
        PRIVATE_REPOS_INSTALL_HINT
    );
    let installed = GithubRepoList {
        repos: public.repos.clone(),
        installation_count: 1,
    };
    assert_eq!(
        github_private_list_hint(&installed),
        Some(GithubPrivateListHint::GrantAllRepositories)
    );
    let mut secret = picker_remote("acme", "secret");
    secret.private = true;
    let with_private = GithubRepoList {
        repos: vec![secret],
        installation_count: 0,
    };
    assert_eq!(github_private_list_hint(&with_private), None);
    assert_eq!(
        github_account_setup_uri_to_open(GITHUB_SETTINGS_APPS_URL).unwrap(),
        GITHUB_SETTINGS_APPS_URL
    );
    assert_eq!(
        github_account_setup_uri_to_open(GITHUB_SETTINGS_INSTALLATIONS_URL).unwrap(),
        GITHUB_SETTINGS_INSTALLATIONS_URL
    );
    assert!(github_account_setup_uri_to_open("https://github.com/settings/apps/extra").is_err());
    assert!(github_account_setup_uri_to_open("https://evil.example/settings/apps").is_err());
}

#[test]
fn t_list_skips_evil_clone_url_keeps_sibling() {
    let transport = MockTransport::json(
        200,
        r#"[{"name":"bad","owner":{"login":"acme"},"clone_url":"https://evil.example/acme/bad.git","private":true},{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]"#,
    );
    let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].slug(), "acme/secret");
    assert!(listed[0].private);
}

#[test]
fn t_merge_private_flag_wins() {
    let mut into = vec![GithubRemoteRepo::new(
        "acme",
        "app",
        "https://github.com/acme/app.git",
        false,
    )];
    merge_github_remote_repos(
        &mut into,
        vec![GithubRemoteRepo::new(
            "Acme",
            "App",
            "https://github.com/acme/app.git",
            true,
        )],
    );
    assert_eq!(into.len(), 1);
    assert!(into[0].private);
}

#[test]
fn t2_picker_skips_remotes_when_cache_empty() {
    assert!(!github_picker_should_read_remotes(&[]));
    assert!(github_picker_should_read_remotes(&[picker_remote(
        "acme", "app"
    )]));
}

#[test]
fn t3_picker_expand_may_list_open_must_not() {
    assert!(github_list_repos_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_list_repos_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
    assert!(!github_picker_open_uses_transport());
}

#[test]
fn t4_picker_github_catalog_button_follows_sign_in() {
    assert!(github_catalog_button_visible(true));
    assert!(github_catalog_button_visible(false));
    assert!(github_catalog_shortcut_enabled(true));
    assert!(github_catalog_shortcut_enabled(false));
    assert_eq!(github_warmup_fraction(0, 0), 0.0);
    assert_eq!(github_warmup_fraction(1, 4), 0.25);
    assert!(github_warmup_label(0, 4, std::time::Duration::from_secs(0)).contains("Estimating"));
    assert!(!github_picker_open_uses_transport());
}

#[test]
fn t10c_catalog_opens_on_listed_worktree() {
    let listed = vec![picker_remote("acme", "other"), picker_remote("acme", "app")];
    let opened = picker_local("acme", "app");
    assert_eq!(
        github_catalog_slug_for_opened(Some(&opened), &listed).as_deref(),
        Some("acme/app")
    );
    assert_eq!(
        github_catalog_slug_for_opened(Some(&picker_local("acme", "missing")), &listed),
        None
    );
    assert_eq!(github_catalog_slug_for_opened(None, &listed), None);
    assert_eq!(
        github_catalog_initial_slug(None, Some("acme/app"), &listed).as_deref(),
        Some("acme/app")
    );
    assert_eq!(
        github_catalog_initial_slug(Some("acme/other"), Some("acme/app"), &listed).as_deref(),
        Some("acme/other")
    );
    assert_eq!(
        github_catalog_initial_slug(None, None, &listed).as_deref(),
        Some("acme/other")
    );
    assert_eq!(
        github_catalog_initial_slug(Some("acme/gone"), Some("acme/app"), &listed).as_deref(),
        Some("acme/app")
    );
    assert!(!github_catalog_show_local_row(false, None));
    assert!(!github_catalog_show_local_row(false, Some("acme/app")));
    assert!(github_catalog_show_local_row(true, None));
    assert!(github_catalog_show_local_row(true, Some("  ")));
    assert!(!github_catalog_show_local_row(true, Some("acme/app")));
    assert_eq!(GITHUB_CATALOG_OPEN_HEADING, "Open now");
    assert_eq!(GITHUB_CATALOG_LOCAL_HEADING, "Local Repositories");
    assert_eq!(GITHUB_CATALOG_REMOTE_HEADING, "On GitHub");
    assert_eq!(GITHUB_CATALOG_ARCHIVES_FOOTER, "Archived Repositories");
    assert_eq!(GITHUB_CATALOG_LOCAL_SUBTITLE, "Local Repository");
    assert!(!catalog_on_github_visible(false));
    assert!(catalog_on_github_visible(true));
    assert_eq!(
        catalog_section_labels(true),
        vec![
            "Open now",
            "On GitHub",
            "Local Repositories",
            "Archived Repositories",
        ]
    );
    assert_eq!(
        catalog_section_labels(false),
        vec!["Open now", "Local Repositories", "Archived Repositories",]
    );
    assert_eq!(catalog_membership(true, true), CatalogMembership::OpenNow);
    assert_eq!(catalog_membership(true, false), CatalogMembership::OpenNow);
    assert_eq!(catalog_membership(false, true), CatalogMembership::OnGitHub);
    assert_eq!(catalog_membership(false, false), CatalogMembership::Local);
    let owners = ["RepoRet", "shainemeister", "RepoRet", "RepoRetLabs", "  "];
    let sections = github_owner_sections(&owners, "shainemeister");
    assert_eq!(sections.len(), 3);
    assert_eq!(sections[0].owner, "shainemeister");
    assert_eq!(sections[0].indexes, vec![1]);
    assert_eq!(sections[1].owner, "RepoRet");
    assert_eq!(sections[1].indexes, vec![0, 2]);
    assert_eq!(sections[2].owner, "RepoRetLabs");
    assert_eq!(sections[2].indexes, vec![3]);
    let alpha = github_owner_sections(&owners, "");
    assert_eq!(alpha[0].owner, "RepoRet");
    assert_eq!(alpha[1].owner, "RepoRetLabs");
    assert_eq!(alpha[2].owner, "shainemeister");
    assert!(!catalog_github_row_visible("Acme/App", Some("acme/app")));
    assert!(catalog_github_row_visible("acme/other", Some("acme/app")));
    assert!(catalog_github_row_visible("acme/app", None));
    assert!(!catalog_github_row_visible("  ", Some("acme/app")));
    assert_eq!(
        github_open_repo_designation(false, false),
        "Local Repository"
    );
    assert_eq!(
        github_open_repo_designation(true, false),
        "Public · On device"
    );
    assert_eq!(
        github_open_repo_designation(true, true),
        "Private · On device"
    );
    assert_eq!(GITHUB_CATALOG_CREATE_PUSH, "Create & Push");
    assert_eq!(GITHUB_CATALOG_CREATE_PUSH_TIP, "Create & Push to GitHub");
    assert!(github_clean_account_visible(true));
    assert!(!github_clean_account_visible(false));
}

#[test]
fn linked_clone_keeps_repository_management_open() {
    assert!(
        github_management_stays_open(false, false, false),
        "a linked clone with local files keeps Repository Management open"
    );
    assert!(
        !github_commit_items_present(true, false),
        "a linked clone has no commit items to close that page"
    );
    assert!(!github_management_stays_open(false, true, false));
    assert!(github_commit_items_present(true, true));
    assert!(!github_management_stays_open(false, false, true));
    assert!(github_management_stays_open(true, true, false));
    let changes = include_str!("../app/window/files_changes.rs");
    assert!(
        changes.contains("github_management_stays_open"),
        "the GitHub tab uses the linked-clone page rule"
    );
    assert!(
        changes.contains("github_commit_items_present"),
        "the page stays open when a linked clone has no commit items"
    );
}

#[test]
fn t10_catalog_row_copy_open_vs_clone() {
    assert_eq!(
        github_catalog_row_subtitle(false, true),
        "Public · On device"
    );
    assert_eq!(
        github_catalog_row_subtitle(true, false),
        "Private · Cloud stored"
    );
    assert_eq!(
        github_catalog_row_suffix_icon(true),
        GITHUB_CATALOG_OPEN_ICON
    );
    assert_eq!(
        github_catalog_row_suffix_icon(false),
        GITHUB_CATALOG_CLOUD_ICON
    );
}

#[test]
fn t10b_catalog_update_check_is_row_select_not_open() {
    assert!(github_catalog_update_check_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(github_catalog_update_check_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_catalog_update_check_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
    assert!(!github_catalog_update_check_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_catalog_update_check_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_catalog_update_check_is_allowed(
        GithubNetworkReason::OpenRepo
    ));
    assert!(!github_picker_open_uses_transport());
    assert_eq!(
        github_catalog_primary_from_need(crate::git::CatalogUpdateNeed::Fetch),
        GithubCatalogPrimary::Pull
    );
    assert_eq!(
        github_catalog_primary_from_need(crate::git::CatalogUpdateNeed::Pull),
        GithubCatalogPrimary::Pull
    );
    assert_eq!(GITHUB_CATALOG_PULL_COMPLETE, "Pull complete.");
    assert!(!github_catalog_row_push_highlight(None));
    assert!(!github_catalog_row_push_highlight(Some(0)));
    assert!(github_catalog_row_push_highlight(Some(1)));
    assert_eq!(GITHUB_CATALOG_REFRESH, "Refresh");
    assert_eq!(GITHUB_CATALOG_REFRESHING, "Refreshing…");
    assert_eq!(GITHUB_CATALOG_REFRESH_ICON, "view-refresh-symbolic");
    assert!(github_catalog_pull_conflicts_body().contains(CONFLICT_LOCAL_TITLE));
    assert!(github_catalog_pull_conflicts_body().contains(CONFLICT_PULL_TITLE));
    assert_eq!(CONFLICT_LOCAL_TITLE, "Local Commit Data");
    assert_eq!(CONFLICT_PULL_TITLE, "Pull Commit Data");
    assert_eq!(CONFLICT_USE_LOCAL, "Local");
    assert_eq!(CONFLICT_USE_PULL, "Pull");
    assert_eq!(CONFLICT_USE_BOTH, "Use Both");
    assert_eq!(both_order_icon(false, false), None);
    assert_eq!(
        both_order_icon(true, false),
        Some(CONFLICT_ORDER_NEWEST_ICON)
    );
    assert_eq!(
        both_order_icon(false, true),
        Some(CONFLICT_ORDER_OLDEST_ICON)
    );
    assert_eq!(CONFLICT_BOTH_ORDER, "Merge Order");
    assert_eq!(CONFLICT_BOTH_NEWEST, "Newest");
    assert_eq!(CONFLICT_BOTH_OLDEST, "Oldest");
    assert_eq!(CONFLICT_HUNK_SELECTION, "Hunk selection");
    assert_eq!(CONFLICT_RESULT_TITLE, "Result");
    assert_eq!(CONFLICT_STAGE_WORKTREE, "Stage resolution");
    assert_eq!(GITHUB_CATALOG_PULL_RESOLVE, "Resolve conflicts");
    assert_eq!(
        github_catalog_pull_conflicts_paths(&["a.rs".into(), "b.rs".into(), "c.rs".into(),], 2),
        "a.rs\nb.rs\nand 1 more file"
    );
    assert!(!github_catalog_pull_conflicts_body()
        .to_ascii_lowercase()
        .contains("token"));
    assert!(github_catalog_pull_error_is_dirty("dirty worktree"));
    assert!(!github_catalog_pull_error_is_dirty("authentication failed"));
    assert!(github_catalog_pull_error_is_merge_in_progress(
        "merge in progress"
    ));
    assert_eq!(merge_open_followup(2, true), MergeOpenFollowup::Resolve);
    assert_eq!(merge_open_followup(1, false), MergeOpenFollowup::Resolve);
    assert_eq!(merge_open_followup(0, true), MergeOpenFollowup::Stage);
    assert_eq!(merge_open_followup(0, false), MergeOpenFollowup::Continue);
    assert_eq!(GITHUB_CATALOG_PULL_DIRTY_HEADING, "Cannot pull");
    assert_eq!(GITHUB_CATALOG_PULL_STAGE, "Stage for commit");
    assert_eq!(GITHUB_CATALOG_PULL_ASSIST_WIDTH, 360);
    assert_eq!(GITHUB_CATALOG_PULL_DIRTY_WIDTH, 420);
    assert!(github_catalog_pull_dirty_body().contains("Stage"));
    assert!(github_catalog_pull_dirty_body().contains("uncommitted"));
    assert!(!github_catalog_pull_dirty_body()
        .to_ascii_lowercase()
        .contains("token"));
    assert_eq!(
        github_catalog_primary_from_need(crate::git::CatalogUpdateNeed::Current),
        GithubCatalogPrimary::Open
    );
}

#[test]
fn github_clone_confirm_body_is_dest_only() {
    let body = github_clone_confirm_body("~/code/app");
    assert_eq!(body, "This will clone a copy into ~/code/app.");
    assert!(!body.to_ascii_lowercase().contains("token"));
    assert!(!body.to_ascii_lowercase().contains("credential"));
}

#[test]
fn t10_picker_clone_is_user_confirm() {
    assert!(github_clone_is_allowed(GithubNetworkReason::UserConfirm));
    assert!(!github_clone_is_allowed(GithubNetworkReason::PickerOpen));
    assert!(!github_clone_is_allowed(GithubNetworkReason::Timer));
    assert!(!github_clone_is_allowed(GithubNetworkReason::ModeEnter));
    assert!(!github_clone_is_allowed(GithubNetworkReason::OpenRepo));
    assert!(!github_picker_open_uses_transport());
    assert!(!github_list_repos_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
}

#[test]
fn t11_picker_clone_destination_stays_under_grant() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let grant = tmp.path();
    std::fs::create_dir_all(grant).expect("grant");
    let repo = picker_remote("acme", "app");
    let dest = crate::library::resolve_clone_destination(grant, &repo.name).expect("dest");
    assert_eq!(dest, grant.canonicalize().expect("canon").join("app"));
    assert!(crate::library::is_clone_folder_name(&repo.name));
    assert!(crate::library::resolve_clone_destination(grant, "..").is_err());
    assert!(crate::library::resolve_clone_destination(grant, "a/b").is_err());
    std::fs::create_dir_all(dest).expect("exists");
    assert!(crate::library::resolve_clone_destination(grant, &repo.name).is_err());
}

#[test]
fn t11_create_repo_parse_error_and_no_force() {
    let body = github_create_repo_body("app", true, None).expect("body");
    assert!(body.contains("\"auto_init\":false"));
    assert!(!body.contains("force"));
    assert!(github_create_repo_body("", false, None).is_err());
    assert!(github_create_repo_body("a/b", false, None).is_err());
    let created = parse_created_repo(
            r#"{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":true}"#,
        )
        .expect("created");
    assert_eq!(created.slug(), "acme/app");
    assert!(created.private);
    assert!(parse_created_repo(r#"{"owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}"#).is_err());
    assert_eq!(
        parse_github_error_message(r#"{"message":"name already exists on this account"}"#).unwrap(),
        "name already exists on this account"
    );
    assert!(parse_github_error_message("{}").is_err());
    assert!(github_create_repo_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_create_repo_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_create_repo_is_allowed(GithubNetworkReason::Timer));
    assert!(!github_mode_enter_uses_transport());
    let transport = MockTransport::json(
        201,
        r#"{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}"#,
    );
    let repo = create_user_repo(&transport, "ghu_test", "app", false, None).expect("create");
    assert_eq!(repo.slug(), "acme/app");
    let posts = transport.json_posts.borrow();
    assert_eq!(posts[0].url, USER_REPOS_CREATE_URL);
    assert!(!posts[0].body.contains("force"));
    let err_transport =
        MockTransport::json(422, r#"{"message":"name already exists on this account"}"#);
    match create_user_repo(&err_transport, "ghu_test", "app", false, None) {
        Err(GitHubError::ApiMessage(msg)) => {
            assert_eq!(msg, "name already exists on this account");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn t12_origin_url_is_https_without_token() {
    let repo = GithubRemoteRepo::new("acme", "app", "https://github.com/acme/app.git", false);
    assert_eq!(
        github_origin_url(&repo).unwrap(),
        "https://github.com/acme/app.git"
    );
    assert!(!github_origin_url(&repo).unwrap().contains('@'));
    let tokened = GithubRemoteRepo {
        clone_url: "https://ghu_leak@github.com/acme/app.git".into(),
        ..repo.clone()
    };
    assert!(github_origin_url(&tokened).is_err());
}

fn sample_pulls_json() -> &'static str {
    r#"[{"number":12,"title":"Fix the thing","html_url":"https://github.com/acme/app/pull/12","draft":false,"body":"Please review."},{"number":13,"title":"WIP","html_url":"https://github.com/acme/app/pull/13","draft":true,"body":null}]"#
}

#[test]
fn t13_parse_repo_pulls_requires_fields_and_allowlist() {
    let repo = sample_repo();
    let pulls = parse_repo_pulls(sample_pulls_json(), &repo).expect("pulls");
    assert_eq!(pulls.len(), 2);
    assert_eq!(pulls[0].number, 12);
    assert_eq!(pulls[0].title, "Fix the thing");
    assert_eq!(pulls[0].html_url, "https://github.com/acme/app/pull/12");
    assert!(!pulls[0].draft);
    assert_eq!(pulls[0].body, "Please review.");
    assert!(pulls[1].draft);
    assert!(pulls[1].body.is_empty());
    assert_eq!(
        github_browser_uri_to_open(&pulls[0].html_url, &repo).unwrap(),
        pulls[0].html_url
    );
    assert!(parse_repo_pulls(
        r#"[{"title":"x","html_url":"https://github.com/acme/app/pull/1","draft":false}]"#,
        &repo
    )
    .is_err());
    assert!(parse_repo_pulls(
        r#"[{"number":1,"html_url":"https://github.com/acme/app/pull/1","draft":false}]"#,
        &repo
    )
    .is_err());
    assert!(parse_repo_pulls(r#"[{"number":1,"title":"x","draft":false}]"#, &repo).is_err());
    assert!(parse_repo_pulls(
        r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/pull/1"}]"#,
        &repo
    )
    .is_err());
    assert!(parse_repo_pulls(
            r#"[{"number":1,"title":"x","html_url":"https://evil.example/acme/app/pull/1","draft":false}]"#,
            &repo
        )
        .is_err());
    assert!(parse_repo_pulls(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/other/app/pull/1","draft":false}]"#,
            &repo
        )
        .is_err());
    assert!(parse_repo_pulls(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/issues/1","draft":false}]"#,
            &repo
        )
        .is_err());
    let transport = MockTransport::json(200, sample_pulls_json());
    let listed = list_repo_pulls(&transport, "ghu_test", &repo).expect("list");
    assert_eq!(listed.len(), 2);
    let gets = transport.gets.borrow();
    assert_eq!(gets[0].url, github_pulls_api_url(&repo).unwrap());
    assert_eq!(gets[0].access_token, "ghu_test");
}

#[test]
fn t14_pulls_list_is_explicit_not_timer() {
    assert!(github_list_pulls_is_allowed(
        GithubNetworkReason::UserRefresh
    ));
    assert!(github_list_pulls_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_list_pulls_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_list_pulls_is_allowed(GithubNetworkReason::Timer));
    assert!(!github_list_pulls_is_allowed(GithubNetworkReason::OpenRepo));
    assert!(!github_mode_enter_uses_transport());
}

fn sample_issues_json() -> &'static str {
    r#"[{"number":7,"title":"Bug","html_url":"https://github.com/acme/app/issues/7","state":"open","body":"It broke."},{"number":12,"title":"A PR","html_url":"https://github.com/acme/app/pull/12","state":"open","pull_request":{"url":"https://api.github.com/repos/acme/app/pulls/12"}}]"#
}

#[test]
fn t15_parse_repo_issues_requires_fields_and_skips_pulls() {
    let repo = sample_repo();
    let issues = parse_repo_issues(sample_issues_json(), &repo).expect("issues");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].number, 7);
    assert_eq!(issues[0].title, "Bug");
    assert_eq!(issues[0].html_url, "https://github.com/acme/app/issues/7");
    assert_eq!(issues[0].state, "open");
    assert_eq!(issues[0].body, "It broke.");
    assert_eq!(
        github_browser_uri_to_open(&issues[0].html_url, &repo).unwrap(),
        issues[0].html_url
    );
    assert!(parse_repo_issues(
        r#"[{"title":"x","html_url":"https://github.com/acme/app/issues/1","state":"open"}]"#,
        &repo
    )
    .is_err());
    assert!(parse_repo_issues(
        r#"[{"number":1,"html_url":"https://github.com/acme/app/issues/1","state":"open"}]"#,
        &repo
    )
    .is_err());
    assert!(parse_repo_issues(r#"[{"number":1,"title":"x","state":"open"}]"#, &repo).is_err());
    assert!(parse_repo_issues(
        r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/issues/1"}]"#,
        &repo
    )
    .is_err());
    assert!(parse_repo_issues(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/pull/1","state":"open"}]"#,
            &repo
        )
        .is_err());
    assert!(parse_repo_issues(
            r#"[{"number":1,"title":"x","html_url":"https://evil.example/acme/app/issues/1","state":"open"}]"#,
            &repo
        )
        .is_err());
    assert!(github_list_issues_is_allowed(
        GithubNetworkReason::UserRefresh
    ));
    assert!(github_list_issues_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_list_issues_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_list_issues_is_allowed(GithubNetworkReason::Timer));
    assert!(!github_mode_enter_uses_transport());
    let transport = MockTransport::json(200, sample_issues_json());
    let listed = list_repo_issues(&transport, "ghu_test", &repo).expect("list");
    assert_eq!(listed.len(), 1);
    let gets = transport.gets.borrow();
    assert_eq!(gets[0].url, github_issues_api_url(&repo).unwrap());
}

#[test]
fn t16_https_git_oauth_never_in_debug() {
    let auth = github_https_git_auth("https://github.com/acme/app.git", Some(FIXTURE_ACCESS))
        .expect("https oauth");
    assert_eq!(auth.username(), "x-access-token");
    assert_eq!(auth.domain(), "github.com");
    assert_eq!(auth.password(), FIXTURE_ACCESS);
    let debug = format!("{auth:?}");
    let display = format!("{auth}");
    assert!(!debug.contains(FIXTURE_ACCESS));
    assert!(!display.contains(FIXTURE_ACCESS));
    assert!(!debug.contains("ghu_"));
    assert!(!display.contains("ghu_"));
    assert!(github_https_git_auth(
        "https://ghu_leak@github.com/acme/app.git",
        Some(FIXTURE_ACCESS)
    )
    .is_none());
    assert!(github_https_git_auth("https://github.com/acme/app.git", Some("")).is_none());
    assert!(github_https_git_auth("https://github.com/acme/app.git", None).is_none());
    assert!(
        github_https_git_auth("http://github.com/acme/app.git", Some(FIXTURE_ACCESS)).is_none()
    );
    let tokens = TokenSet {
        access_token: FIXTURE_ACCESS.into(),
        refresh_token: Some(FIXTURE_REFRESH.into()),
        expires_in: None,
        refresh_token_expires_in: None,
        token_type: None,
        access_expires_at: None,
        refresh_expires_at: None,
    };
    assert_tokens_redacted(&format!("{tokens:?}"));
    assert_tokens_redacted(&format!("{tokens}"));
}

#[test]
fn t17_ssh_git_does_not_use_oauth_and_fetch_push_stay_explicit() {
    assert!(github_https_git_auth("git@github.com:acme/app.git", Some(FIXTURE_ACCESS)).is_none());
    assert!(
        github_https_git_auth("ssh://git@github.com/acme/app.git", Some(FIXTURE_ACCESS)).is_none()
    );
    assert!(github_oauth_git_https_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(github_oauth_git_https_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_oauth_git_https_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_oauth_git_https_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_oauth_git_https_is_allowed(
        GithubNetworkReason::OpenRepo
    ));
    assert!(!github_mode_enter_uses_transport());
}

#[test]
fn t5_push_diagnostic_fetch_is_explicit() {
    assert!(github_push_diagnostic_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(github_push_diagnostic_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_push_diagnostic_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_push_diagnostic_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_push_diagnostic_is_allowed(
        GithubNetworkReason::OpenRepo
    ));
    assert!(!github_mode_enter_uses_transport());
}

fn publish_plan(
    remotes: &[(&str, &str)],
    login: &str,
    cache: &[GithubRemoteRepo],
    basename: Option<&str>,
    head_born: bool,
) -> PublishPlan {
    github_publish_plan(remotes.iter().copied(), login, cache, basename, head_born)
}

#[test]
fn t1_publish_no_remotes_signed_in_born_is_create_and_push() {
    let plan = publish_plan(&[], "octocat", &[], Some("git-manager"), true);
    assert_eq!(plan.need, PublishNeed::CreateAndPush);
    assert_eq!(plan.suggested_name, "git-manager");
    let signed_out = publish_plan(&[], "", &[], Some("git-manager"), true);
    assert_eq!(signed_out.need, PublishNeed::SignInFirst);
    assert!(!github_mode_enter_uses_transport());
}

#[test]
fn t2_publish_github_remote_is_push_existing_even_if_cache_empty() {
    let remotes = [("origin", "https://github.com/acme/app.git")];
    let empty = publish_plan(&remotes, "acme", &[], None, true);
    assert_eq!(empty.need, PublishNeed::PushExisting);
    assert_eq!(empty.suggested_name, "app");
    let other = [picker_remote("other", "repo")];
    let missed = publish_plan(&remotes, "ACME", &other, Some("folder"), true);
    assert_eq!(missed.need, PublishNeed::PushExisting);
    assert_eq!(missed.suggested_name, "app");
}

#[test]
fn t3_publish_non_github_remotes_are_push_existing() {
    let remotes = [("origin", "https://gitlab.com/acme/app.git")];
    let plan = publish_plan(&remotes, "acme", &[], Some("app"), true);
    assert_eq!(plan.need, PublishNeed::PushExisting);
}

#[test]
fn repository_remote_offer_keeps_create_off_a_foreign_origin() {
    use std::path::Path;
    assert_eq!(
        repository_remote_offer([], "octocat", true),
        RepositoryRemoteOffer::CreateAndPush
    );
    assert_eq!(
        repository_remote_offer(
            [("origin", "git@other.example:acme/app.git")],
            "octocat",
            true
        ),
        RepositoryRemoteOffer::PullPush
    );
    assert_ne!(
        repository_remote_offer(
            [("origin", "git@other.example:acme/app.git")],
            "octocat",
            true
        ),
        RepositoryRemoteOffer::CreateAndPush
    );
    assert_eq!(
        repository_remote_offer([("origin", "git@github.com:acme/app.git")], "acme", true),
        RepositoryRemoteOffer::PullPush
    );
    assert_eq!(
        repository_remote_offer([("origin", "git@github.com:acme/app.git")], "octocat", true),
        RepositoryRemoteOffer::RefuseOtherOwner
    );
    let captured = Path::new("/projects/notes");
    let switched = Path::new("/projects/other");
    let step = publish_continuation(captured, Some(switched), false, false, true, false);
    assert_eq!(step.path.as_path(), captured);
    assert_ne!(step.path.as_path(), switched);
    assert!(step.add_origin);
    assert!(step.push);
}

#[test]
fn t4_publish_folder_basename_is_suggestion_only() {
    let remotes = [("origin", "https://github.com/acme/app.git")];
    let with_remote = publish_plan(&remotes, "acme", &[], Some("other-name"), true);
    assert_eq!(with_remote.need, PublishNeed::PushExisting);
    assert_eq!(with_remote.suggested_name, "app");
    let no_remote = publish_plan(&[], "acme", &[], Some("other-name"), true);
    assert_eq!(no_remote.need, PublishNeed::CreateAndPush);
    assert_eq!(no_remote.suggested_name, "other-name");
    let invalid = publish_plan(&[], "acme", &[], Some("a/b"), true);
    assert_eq!(invalid.need, PublishNeed::CreateAndPush);
    assert!(invalid.suggested_name.is_empty());
}

#[test]
fn t5_publish_other_owner_is_not_create_and_push() {
    let remotes = [("origin", "https://github.com/acme/app.git")];
    let plan = publish_plan(&remotes, "octocat", &[], None, true);
    assert_ne!(plan.need, PublishNeed::CreateAndPush);
    assert_eq!(plan.need, PublishNeed::RefuseOtherOwner);
}

#[test]
fn t6_publish_unborn_without_remotes_is_refused() {
    assert_eq!(
        publish_plan(&[], "acme", &[], Some("app"), false).need,
        PublishNeed::RefuseUnborn
    );
    assert_eq!(
        publish_plan(&[], "", &[], None, false).need,
        PublishNeed::RefuseUnborn
    );
}

#[test]
fn t7_publish_create_body_description_optional_no_templates() {
    let without = github_create_repo_body("app", true, None).expect("body");
    assert!(without.contains("\"name\":\"app\""));
    assert!(without.contains("\"private\":true"));
    assert!(without.contains("\"auto_init\":false"));
    assert!(!without.contains("description"));
    assert!(!without.contains("license"));
    assert!(!without.contains("gitignore"));
    let blank = github_create_repo_body("app", false, Some("   ")).expect("blank");
    assert!(!blank.contains("description"));
    assert!(blank.contains("\"private\":false"));
    let with = github_create_repo_body("app", false, Some("  A library  ")).expect("desc");
    assert!(with.contains("\"description\":\"A library\""));
    assert!(with.contains("\"auto_init\":false"));
    assert!(!with.contains("license_template"));
    assert!(!with.contains("gitignore_template"));
    let licensed =
        github_create_repo_body_with_license("app", true, None, Some("mit")).expect("license");
    assert!(licensed.contains("\"license_template\":\"mit\""));
    assert!(licensed.contains("\"auto_init\":false"));
    assert!(!licensed.contains("gitignore"));
    let omitted =
        github_create_repo_body_with_license("app", true, Some("Notes"), Some("  ")).expect("omit");
    assert!(!omitted.contains("license"));
    assert!(
        github_create_repo_body_with_license("app", true, None, Some("not-a-license")).is_err()
    );
    let transport = MockTransport::json(
        201,
        r#"{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}"#,
    );
    create_user_repo(&transport, "ghu_test", "app", false, Some("A library")).expect("create");
    assert!(transport.json_posts.borrow()[0]
        .body
        .contains("\"description\":\"A library\""));
}

#[test]
fn t7b_publish_owner_is_user_or_org_and_license_menu_has_spdx() {
    assert_eq!(
        github_create_repo_url("octocat", "octocat").expect("user"),
        USER_REPOS_CREATE_URL
    );
    assert_eq!(
        github_create_repo_url("", "octocat").expect("blank owner"),
        USER_REPOS_CREATE_URL
    );
    assert_eq!(
        github_create_repo_url("Acme", "octocat").expect("org"),
        format!("{ORG_REPOS_CREATE_PREFIX}Acme{ORG_REPOS_CREATE_SUFFIX}")
    );
    assert!(github_create_repo_url("a/b", "octocat").is_err());
    let labels = github_license_menu_labels();
    assert_eq!(labels[0], GITHUB_LICENSE_NONE);
    assert!(labels.iter().any(|label| label.contains("MIT")));
    assert!(labels.iter().any(|label| label.contains("Apache-2.0")));
    assert!(github_license_template_at(0).is_none());
    assert_eq!(github_license_template_at(1), Some("mit"));
    let text = github_license_text("mit", 2026, "Ada Lovelace").expect("mit");
    assert!(text.contains("Copyright (c) 2026 Ada Lovelace"));
    assert!(!text.contains("[year]"));
    assert!(!text.contains("[fullname]"));
    assert!(github_license_text("nope", 2026, "Ada").is_none());
    let holder = github_license_text("bsd-2-clause", 2026, "  ").expect("bsd");
    assert!(holder.contains("the copyright holder"));
    let orgs = parse_user_org_logins(
        r#"[{"login":"Widgets"},{"login":"widgets"},{"login":"../x"},{"id":1},{"login":"Acme"}]"#,
    )
    .expect("orgs");
    assert_eq!(orgs, vec!["Acme".to_string(), "Widgets".to_string()]);
    assert_eq!(
        github_publish_owners("octocat", &orgs),
        vec![
            "octocat".to_string(),
            "Acme".to_string(),
            "Widgets".to_string()
        ]
    );
    assert_eq!(
        github_publish_owners("acme", &["Acme".to_string()]),
        vec!["acme".to_string()]
    );
    assert!(github_list_orgs_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_list_orgs_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(!github_list_orgs_is_allowed(GithubNetworkReason::Timer));
    let transport = MockTransport::json(
        201,
        r#"{"name":"app","owner":{"login":"Acme"},"clone_url":"https://github.com/Acme/app.git","private":true}"#,
    );
    create_github_repo(
        &transport,
        "ghu_test",
        "Acme",
        "octocat",
        "app",
        true,
        Some("A library"),
        Some("mit"),
    )
    .expect("org create");
    let posts = transport.json_posts.borrow();
    assert_eq!(
        posts[0].url,
        format!("{ORG_REPOS_CREATE_PREFIX}Acme{ORG_REPOS_CREATE_SUFFIX}")
    );
    assert!(posts[0].body.contains("\"license_template\":\"mit\""));
    assert!(posts[0].body.contains("\"auto_init\":false"));
    let listed = MockTransport::json(200, r#"[{"login":"Acme"}]"#);
    assert_eq!(
        list_user_orgs(&listed, "ghu_test").expect("list"),
        vec!["Acme".to_string()]
    );
    assert_eq!(listed.gets.borrow()[0].url, USER_ORGS_URL);
}

#[test]
fn t8_publish_create_name_must_be_a_path_segment() {
    assert!(github_create_repo_body("", false, None).is_err());
    assert!(github_create_repo_body("  ", false, Some("desc")).is_err());
    assert!(github_create_repo_body("a/b", false, None).is_err());
    assert!(github_create_repo_body(".", true, None).is_err());
}

#[test]
fn t9_create_and_push_is_user_confirm() {
    assert!(github_create_and_push_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_create_and_push_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(!github_create_and_push_is_allowed(
        GithubNetworkReason::OpenRepo
    ));
    assert!(!github_create_and_push_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_create_and_push_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_create_and_push_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
    assert!(!github_mode_enter_uses_transport());
}

#[test]
fn t10_publish_after_create_adds_https_origin_without_userinfo() {
    let after = github_publish_after_create(true, false);
    assert!(after.add_origin);
    let repo = picker_remote("acme", "app");
    let url = github_origin_url(&repo).expect("origin");
    assert_eq!(url, "https://github.com/acme/app.git");
    assert!(!url.contains('@'));
}

#[test]
fn t11_publish_after_create_skips_fetch_and_may_push() {
    let after = github_publish_after_create(true, false);
    assert!(after.push);
    assert!(after.skip_diagnostic_fetch);
}

#[test]
fn t12b_refresh_deleted_candidates_are_missing_account_repos() {
    let fresh = [picker_remote("acme", "kept")];
    let previous = [
        picker_remote("acme", "kept"),
        picker_remote("acme", "gone"),
        GithubRemoteRepo::new("other", "lib", "https://github.com/other/lib.git", true),
    ];
    let local = [
        picker_local("acme", "kept"),
        picker_local("ACME", "gone"),
        picker_local("acme", "only-local"),
        picker_local("other", "lib"),
        picker_local("torvalds", "linux"),
    ];
    let slugs: Vec<String> = github_refresh_deleted_candidates("acme", &fresh, &previous, &local)
        .iter()
        .map(GithubRepoRef::slug)
        .collect();
    assert_eq!(
        slugs,
        vec![
            "ACME/gone".to_string(),
            "acme/only-local".to_string(),
            "other/lib".to_string(),
        ]
    );
    assert!(
        github_refresh_deleted_candidates("acme", &fresh, &fresh, &local)
            .iter()
            .any(|repo| repo.name == "only-local")
    );
    assert!(github_refresh_deleted_candidates(
        "",
        &fresh,
        &fresh,
        &[picker_local("torvalds", "linux")]
    )
    .is_empty());
}

#[test]
fn t12c_bad_github_credentials_are_not_a_missing_repo() {
    assert!(github_saved_token_is_corrupt("not a token"));
    assert!(github_saved_token_is_corrupt("ghu_\nbroken"));
    assert!(github_saved_token_is_corrupt("ghu_short"));
    assert!(!github_saved_token_is_corrupt(""));
    assert!(!github_saved_token_is_corrupt("ghu_testaccesstokenfixture"));
    assert!(!github_saved_token_is_corrupt(
        "github_pat_11AAAAAAA0aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    ));
    assert!(github_git_error_is_bad_credentials(
        "too many redirects or authentication replays"
    ));
    assert!(github_git_error_is_bad_credentials(
        "unexpected HTTP status code: 401"
    ));
    assert!(!github_git_error_is_bad_credentials(
        "connection timed out after 4010 ms"
    ));
    assert!(!github_git_error_is_bad_credentials("1401"));
    assert!(github_git_error_is_bad_credentials("Bad credentials"));
    assert!(github_git_error_is_bad_credentials(
        "remote authentication required but no callback set"
    ));
    assert!(!github_git_error_is_bad_credentials(
        "remote repository not found"
    ));
    assert!(!github_git_error_is_bad_credentials(
        "unexpected HTTP status code: 404"
    ));
    assert!(!github_git_error_is_bad_credentials(
        "could not resolve host"
    ));
    assert!(!github_fetch_error_is_missing_repo("authentication failed"));
    assert!(github_git_error_is_connection_lost(
        "failed to connect to github.com: connection timed out"
    ));
    assert!(github_git_error_is_connection_lost(
        "connection timed out after 4010 ms"
    ));
    assert!(github_git_error_is_connection_lost(
        "the remote end hung up unexpectedly"
    ));
    assert!(!github_git_error_is_connection_lost("Bad credentials"));
    assert!(!github_git_error_is_connection_lost(
        "remote repository not found"
    ));
    assert!(github_git_error_is_cancelled("push cancelled"));
    assert!(!github_git_error_is_cancelled(
        "failed to connect to github.com"
    ));
}

#[test]
fn t12_missing_github_repo_keeps_origin() {
    assert!(github_fetch_error_is_missing_repo(
        "unexpected HTTP status code: 404"
    ));
    assert!(github_fetch_error_is_missing_repo(
        "remote repository not found"
    ));
    assert!(!github_fetch_error_is_missing_repo("authentication failed"));
    let keep = github_publish_after_create(true, true);
    assert!(!keep.add_origin);
    assert!(keep.push);
    assert!(keep.skip_diagnostic_fetch);
}

#[test]
fn t13_empty_login_does_not_post() {
    let signed_out = publish_plan(&[], "", &[], Some("app"), true);
    assert_eq!(signed_out.need, PublishNeed::SignInFirst);
    assert!(!github_publish_may_post(signed_out.need));
    let create = publish_plan(&[], "octocat", &[], Some("app"), true);
    assert!(github_publish_may_post(create.need));
}

#[test]
fn t14_create_and_push_is_confirmed_write() {
    assert!(github_create_and_push_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_create_and_push_is_allowed(
        GithubNetworkReason::Timer
    ));
}

#[test]
fn t15_cached_login_name_disables_create_until_renamed() {
    let cache = [picker_remote("octocat", "app")];
    assert!(github_publish_name_taken("octocat", "app", &cache));
    assert!(github_publish_name_taken("Octocat", "APP", &cache));
    assert!(!github_publish_create_enabled("app", "octocat", &cache));
    assert!(github_publish_create_enabled("app-2", "octocat", &cache));
    assert!(!github_publish_name_taken("octocat", "app", &[]));
    assert_eq!(
        github_publish_name_status("app", "octocat", &cache),
        GithubPublishNameStatus::Taken
    );
    assert_eq!(
        github_publish_name_status("", "octocat", &cache),
        GithubPublishNameStatus::Empty
    );
    assert_eq!(
        github_publish_name_status("a/b", "octocat", &cache),
        GithubPublishNameStatus::Invalid
    );
    assert_eq!(
        github_publish_name_status("app-2", "octocat", &cache),
        GithubPublishNameStatus::Available
    );
    assert_eq!(
        github_publish_name_status_copy(GithubPublishNameStatus::Taken, "app"),
        None
    );
    assert_eq!(
        github_publish_name_taken_tooltip(GithubPublishNameStatus::Taken, None, "app").as_deref(),
        Some("A repository named app already exists.")
    );
    assert_eq!(
        github_publish_name_taken_tooltip(GithubPublishNameStatus::Available, Some(true), "app")
            .as_deref(),
        Some("A repository named app already exists.")
    );
    assert_eq!(
        github_publish_name_taken_tooltip(GithubPublishNameStatus::Available, Some(false), "app-2"),
        None
    );
    assert_eq!(
        github_publish_name_mark_tooltip(GithubPublishNameStatus::Invalid, None, "a/b").as_deref(),
        Some("Use letters, numbers, '.', '-', or '_'.")
    );
    assert_eq!(
        github_publish_name_status_copy(GithubPublishNameStatus::Available, "app-2"),
        None
    );
    assert_eq!(
        github_publish_name_mark(GithubPublishNameStatus::Taken, None),
        GithubPublishNameMark::Bad
    );
    assert_eq!(
        github_publish_name_mark(GithubPublishNameStatus::Invalid, None),
        GithubPublishNameMark::Bad
    );
    assert_eq!(
        github_publish_name_mark(GithubPublishNameStatus::Empty, None),
        GithubPublishNameMark::None
    );
    assert_eq!(
        github_publish_name_mark(GithubPublishNameStatus::Available, None),
        GithubPublishNameMark::None
    );
    assert_eq!(
        github_publish_name_mark(GithubPublishNameStatus::Available, Some(true)),
        GithubPublishNameMark::Bad
    );
    assert_eq!(
        github_publish_name_mark(GithubPublishNameStatus::Available, Some(false)),
        GithubPublishNameMark::Ok
    );
    assert!(!github_publish_name_confirmed(
        GithubPublishNameStatus::Available,
        None
    ));
    assert!(github_publish_name_confirmed(
        GithubPublishNameStatus::Available,
        Some(false)
    ));
    assert!(github_publish_name_needs_lookup(
        GithubPublishNameStatus::Available
    ));
    assert!(!github_publish_name_needs_lookup(
        GithubPublishNameStatus::Taken
    ));
    assert_eq!(github_publish_name_ok_icon(), "selection-mode-symbolic");
    assert_eq!(
        github_publish_name_bad_icon(),
        "action-unavailable-symbolic"
    );
    assert_eq!(GITHUB_CREATE_NAME_LOOKUP_MS, 280);
}

#[test]
fn publish_name_mark_follows_status_and_remote() {
    use GithubPublishNameMark as Mark;
    use GithubPublishNameStatus as Status;
    let rows = [
        (Status::Empty, None, Mark::None, None, false),
        (
            Status::Invalid,
            None,
            Mark::Bad,
            Some("Use letters, numbers, '.', '-', or '_'."),
            false,
        ),
        (
            Status::Taken,
            None,
            Mark::Bad,
            Some("A repository named app already exists."),
            false,
        ),
        (Status::Available, None, Mark::None, None, false),
        (Status::Available, Some(false), Mark::Ok, None, true),
        (
            Status::Available,
            Some(true),
            Mark::Bad,
            Some("A repository named app already exists."),
            false,
        ),
    ];
    for (status, remote, mark, tip, confirmed) in rows {
        assert_eq!(github_publish_name_mark(status, remote), mark);
        assert_eq!(
            github_publish_name_mark_tooltip(status, remote, "app").as_deref(),
            tip
        );
        assert_eq!(github_publish_name_confirmed(status, remote), confirmed);
    }
}

#[test]
fn t15b_create_name_exists_get_is_confirm_only() {
    assert!(github_check_repo_name_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_check_repo_name_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_check_repo_name_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_check_repo_name_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    let taken = MockTransport::json(200, &about_json("Hi", 1, 0, 0));
    assert!(
        github_repo_name_exists(&taken, FIXTURE_ACCESS, &picker_local("acme", "app"))
            .expect("exists")
    );
    let free = MockTransport::json(404, r#"{"message":"Not Found"}"#);
    assert!(
        !github_repo_name_exists(&free, FIXTURE_ACCESS, &picker_local("acme", "app"))
            .expect("missing")
    );
}

#[test]
fn t16_publish_dialog_private_defaults_on() {
    assert!(github_publish_private_default());
}

#[test]
fn t17_one_confirm_covers_create_origin_and_push() {
    let after = github_publish_after_create(true, false);
    assert!(after.add_origin);
    assert!(after.push);
}

#[test]
fn t18_standalone_create_does_not_push() {
    let after = github_publish_after_create(false, false);
    assert!(!after.push);
    assert!(!after.add_origin);
}

#[test]
fn t19_push_action_has_no_force() {
    use crate::git::PushAction;
    match PushAction::ConfirmPush {
        PushAction::SkipEven | PushAction::ConfirmPush | PushAction::PauseForPull => {}
    }
}

fn about_json(description: &str, stars: u64, watching: u64, forks: u64) -> String {
    format!(
        r#"{{"description":"{description}","stargazers_count":{stars},"subscribers_count":{watching},"watchers_count":{stars},"forks_count":{forks}}}"#
    )
}

#[test]
fn t20_repo_about_url_allowlists_segments() {
    let repo = picker_local("acme", "app");
    assert_eq!(
        github_repo_about_api_url(&repo).expect("url"),
        "https://api.github.com/repos/acme/app"
    );
    let bad = GithubRepoRef {
        owner: "acme/evil".into(),
        name: "app".into(),
    };
    assert!(github_repo_about_api_url(&bad).is_err());
}

#[test]
fn github_branch_ref_tip_requires_exact_ref_and_commit() {
    let repo = acme_app();
    let source_ref = "refs/heads/topic/release+candidate";
    assert_eq!(
        github_branch_ref_api_url(&repo, source_ref).expect("ref URL"),
        "https://api.github.com/repos/acme/app/git/ref/heads/topic/release%2Bcandidate"
    );
    assert!(
        github_branch_ref_api_url(&repo, "refs/tags/v1").is_err(),
        "only branch refs are eligible"
    );

    let tip = git2::Oid::from_bytes(&[7; 20]).expect("tip");
    let lookup = FakeLookup::answer(
        200,
        Some(10),
        &serde_json::json!({
            "ref": source_ref,
            "object": { "type": "commit", "sha": tip.to_string() }
        })
        .to_string(),
    );
    assert_eq!(github_branch_ref_tip(&lookup, &repo, source_ref), Some(tip));
    assert_eq!(
        lookup.urls.borrow().as_slice(),
        ["https://api.github.com/repos/acme/app/git/ref/heads/topic/release%2Bcandidate"]
    );

    let wrong_ref = FakeLookup::answer(
        200,
        Some(10),
        &serde_json::json!({
            "ref": "refs/heads/other",
            "object": { "type": "commit", "sha": tip.to_string() }
        })
        .to_string(),
    );
    assert_eq!(github_branch_ref_tip(&wrong_ref, &repo, source_ref), None);

    for (status, body) in [
        (
            200,
            serde_json::json!({
                "ref": source_ref,
                "object": { "type": "tag", "sha": tip.to_string() }
            })
            .to_string(),
        ),
        (
            200,
            serde_json::json!({
                "ref": source_ref,
                "object": { "type": "commit", "sha": "not-an-object-id" }
            })
            .to_string(),
        ),
        (200, "{malformed".to_string()),
        (404, String::new()),
    ] {
        let invalid = FakeLookup::answer(status, Some(10), &body);
        assert_eq!(
            github_branch_ref_tip(&invalid, &repo, source_ref),
            None,
            "status {status} and body {body:?} must not confirm a branch tip"
        );
    }
}

#[test]
fn checked_source_tip_reports_safe_failure_causes() {
    let repo = acme_app();
    let source_ref = "refs/heads/main";
    for (status, remaining, body, expected) in [
        (
            403,
            Some(0),
            "private response text",
            SourceTipError::RateLimited,
        ),
        (
            429,
            None,
            "private response text",
            SourceTipError::RateLimited,
        ),
        (403, Some(10), "", SourceTipError::HttpStatus(403)),
        (302, None, "", SourceTipError::HttpStatus(302)),
        (404, None, "", SourceTipError::HttpStatus(404)),
        (
            200,
            Some(10),
            "private response text",
            SourceTipError::InvalidResponse,
        ),
    ] {
        let lookup = FakeLookup::answer(status, remaining, body);
        let error = github_branch_ref_tip_checked(&lookup, &repo, source_ref).unwrap_err();
        assert_eq!(error, expected);
        assert!(!error.to_string().contains("private response text"));
    }
    let lookup = FakeLookup {
        response: Err(GitHubError::Transport("private transport details".into())),
        urls: RefCell::new(Vec::new()),
    };
    let error = github_branch_ref_tip_checked(&lookup, &repo, source_ref).unwrap_err();
    assert_eq!(error, SourceTipError::Unreachable);
    assert!(!error.to_string().contains("private transport details"));
    assert_eq!(
        github_branch_ref_tip_checked(&lookup, &repo, "refs/tags/v1"),
        Err(SourceTipError::InvalidSource)
    );
}

#[test]
fn t21_repo_about_parse_uses_subscribers_not_watchers() {
    let parsed = parse_repo_about(&about_json("A library", 12, 3, 1)).expect("about");
    assert_eq!(parsed.description, "A library");
    assert_eq!(parsed.stars, 12);
    assert_eq!(parsed.watching, 3);
    assert_eq!(parsed.forks, 1);
    let (stars, watching, forks) = github_repo_about_stats_copy(&parsed);
    assert_eq!(stars, "12 Stars");
    assert_eq!(watching, "3 Watching");
    assert_eq!(forks, "1 Forks");
    let no_watchers = parse_repo_about(
        r#"{"description":null,"stargazers_count":0,"watchers_count":9,"forks_count":2}"#,
    )
    .expect("null description");
    assert!(no_watchers.description.is_empty());
    assert_eq!(no_watchers.watching, 0);
    assert_eq!(no_watchers.forks, 2);
    assert!(!parsed.can_push);
    assert!(!no_watchers.can_push);
}

#[test]
fn about_push_permission_follows_the_repo_payload() {
    let push = parse_repo_about(
        r#"{"description":"A library","stargazers_count":1,"subscribers_count":0,"forks_count":0,"permissions":{"push":true}}"#,
    )
    .expect("push");
    assert!(push.can_push);
    let read_only = parse_repo_about(
        r#"{"description":"A library","stargazers_count":1,"subscribers_count":0,"forks_count":0,"permissions":{"push":false,"admin":true}}"#,
    )
    .expect("read only");
    assert!(!read_only.can_push);
    let maintain = parse_repo_about(
        r#"{"description":"A library","stargazers_count":1,"subscribers_count":0,"forks_count":0,"viewerPermission":"MAINTAIN"}"#,
    )
    .expect("maintain");
    assert!(maintain.can_push);
}

#[test]
fn t22_get_repo_about_not_on_mode_enter() {
    assert!(github_get_repo_about_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(github_get_repo_about_is_allowed(
        GithubNetworkReason::UserRefresh
    ));
    assert!(github_get_repo_about_is_allowed(
        GithubNetworkReason::SignIn
    ));
    assert!(github_list_repos_is_allowed(GithubNetworkReason::SignIn));
    assert!(!github_get_repo_about_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_get_repo_about_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_get_repo_about_is_allowed(
        GithubNetworkReason::OpenRepo
    ));
    assert!(!github_get_repo_about_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
    assert!(!github_mode_enter_uses_transport());
    let transport = MockTransport::json(200, &about_json("Hi", 1, 0, 0));
    let about =
        get_repo_about(&transport, FIXTURE_ACCESS, &picker_local("acme", "app")).expect("get");
    assert_eq!(about.description, "Hi");
    assert_eq!(
        transport.gets.borrow()[0].url,
        "https://api.github.com/repos/acme/app"
    );
}

#[test]
fn t23_update_repo_about_patch_description_only() {
    let body = github_update_repo_about_body("  A library  ");
    assert!(body.contains("\"description\":\"A library\""));
    assert!(!body.contains("private"));
    assert!(!body.contains("name"));
    let clear = github_update_repo_about_body("   ");
    assert!(clear.contains("\"description\":\"\""));
    let transport = MockTransport::json(200, &about_json("A library", 12, 3, 1));
    let about = update_repo_about(
        &transport,
        FIXTURE_ACCESS,
        &picker_local("acme", "app"),
        "A library",
    )
    .expect("patch");
    assert_eq!(about.description, "A library");
    let patches = transport.json_patches.borrow();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].url, "https://api.github.com/repos/acme/app");
    assert_eq!(patches[0].access_token, FIXTURE_ACCESS);
    assert!(patches[0].body.contains("\"description\":\"A library\""));
}

#[test]
fn t24_update_repo_about_not_on_timer() {
    assert!(github_update_repo_about_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_update_repo_about_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(!github_update_repo_about_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_update_repo_about_is_allowed(
        GithubNetworkReason::Timer
    ));
    assert!(!github_update_repo_about_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_update_repo_about_is_allowed(
        GithubNetworkReason::OpenRepo
    ));
}

#[test]
fn t25_repo_about_description_clamped() {
    let long = "x".repeat(REPO_DESCRIPTION_MAX + 8);
    let clamped = github_clamp_repo_description(&long);
    assert_eq!(clamped.chars().count(), REPO_DESCRIPTION_MAX);
    let body = github_update_repo_about_body(&long);
    assert!(body.contains(&format!(
        "\"description\":\"{}\"",
        "x".repeat(REPO_DESCRIPTION_MAX)
    )));
}

#[test]
fn t26_about_cache_roundtrip_and_rejects_mismatch() {
    let repo = picker_local("acme", "app");
    let about = GithubRepoAbout {
        description: "A library".into(),
        stars: 12,
        watching: 3,
        forks: 1,
        can_push: false,
    };
    let body = github_about_cache_body(&repo, &about);
    assert!(body.contains("\"version\":1"));
    assert!(!body.contains("access_token"));
    assert!(!body.contains("ghu_"));
    assert!(!body.contains("stargazers_count"));
    assert!(!body.contains("can_push"));
    let parsed = parse_github_about_cache(&body, &repo).expect("cache");
    assert_eq!(parsed, about);
    assert!(!parsed.can_push);
    let mut granted = about.clone();
    granted.can_push = true;
    let stored = github_about_cache_body(&repo, &granted);
    assert!(!stored.contains("can_push"));
    let from_live = parse_github_about_cache(&stored, &repo).expect("cache ignores live push");
    assert!(!from_live.can_push);
    let poisoned = body.replacen('}', r#","can_push":true}"#, 1);
    let from_disk = parse_github_about_cache(&poisoned, &repo).expect("poisoned cache");
    assert!(!from_disk.can_push);
    let other = picker_local("acme", "other");
    assert!(parse_github_about_cache(&body, &other).is_none());
    let tmp = tempfile::tempdir().expect("temp");
    store_repo_about_cache(tmp.path(), &repo, &about).expect("store");
    assert_eq!(
        github_about_cache_path(tmp.path()),
        tmp.path().join(".git-mgr/github/about.json")
    );
    let loaded = load_repo_about_cache(tmp.path(), &repo).expect("load");
    assert_eq!(loaded, about);
    assert!(load_repo_about_cache(tmp.path(), &other).is_none());
}

#[test]
fn t27_about_cache_ignores_unknown_version() {
    let repo = picker_local("acme", "app");
    let body = r#"{"version":2,"owner":"acme","name":"app","description":"x","stars":1,"watching":0,"forks":0}"#;
    assert!(parse_github_about_cache(body, &repo).is_none());
}

#[test]
fn t1_sync_create_and_push_wins() {
    assert_eq!(
        github_sync_plan(
            PublishNeed::CreateAndPush,
            false,
            true,
            4,
            2,
            Some(crate::git::CatalogUpdateNeed::Pull),
        ),
        GithubSyncNeed::CreateAndPush
    );
    assert_eq!(
        shared_primary_label(GithubSyncNeed::CreateAndPush, 4, 2),
        "Create & Push"
    );
}

fn shared_primary_label(need: GithubSyncNeed, ahead: usize, behind: usize) -> String {
    let create = matches!(need, GithubSyncNeed::CreateAndPush);
    repo_panel_view(&RepoPanelFacts {
        has_worktree: true,
        is_open: true,
        offer: if create {
            RepositoryRemoteOffer::CreateAndPush
        } else {
            RepositoryRemoteOffer::PullPush
        },
        linked: !create,
        cloud_only: false,
        head_born: true,
        sync: Some(need),
        ahead,
        behind,
        signed_in: true,
        inflight: RepoInflight::Idle,
        archive: None,
        archive_offer: None,
        about_fetching: false,
        work: None,
    })
    .primary
    .label
}

#[test]
fn t2_sync_conflicts_wins_over_pull_push() {
    assert_eq!(
        github_sync_plan(PublishNeed::PushExisting, true, false, 3, 1, None),
        GithubSyncNeed::Conflicts
    );
    assert_eq!(
        github_sync_plan(PublishNeed::PushExisting, true, false, 2, 0, None),
        GithubSyncNeed::Conflicts
    );
    assert_eq!(
        shared_primary_label(GithubSyncNeed::Conflicts, 0, 1),
        GITHUB_CATALOG_PULL_RESOLVE
    );
}

#[test]
fn t3_sync_dirty_behind_is_pull_dirty_clean_is_pull() {
    assert_eq!(
        github_sync_plan(PublishNeed::PushExisting, false, true, 0, 2, None),
        GithubSyncNeed::PullDirty
    );
    assert_eq!(
        github_sync_plan(PublishNeed::PushExisting, false, false, 0, 2, None),
        GithubSyncNeed::Pull
    );
    assert_eq!(
        shared_primary_label(GithubSyncNeed::PullDirty, 0, 2),
        "Pull 2 Commits"
    );
    assert_eq!(shared_primary_label(GithubSyncNeed::Pull, 0, 0), "Pull");
    assert_eq!(
        shared_primary_label(GithubSyncNeed::Pull, 0, 1),
        "Pull 1 Commit"
    );
    assert_eq!(
        shared_primary_label(
            GithubSyncNeed::Pull,
            0,
            crate::git::UNPUBLISHED_AHEAD_CAP + 1
        ),
        format!("Pull {}+ Commits", crate::git::UNPUBLISHED_AHEAD_CAP)
    );
}

#[test]
fn t4_sync_diverged_is_pull_not_push() {
    assert_eq!(
        github_sync_plan(PublishNeed::PushExisting, false, false, 3, 1, None),
        GithubSyncNeed::Pull
    );
    assert_ne!(
        github_sync_plan(PublishNeed::PushExisting, false, false, 3, 1, None),
        GithubSyncNeed::Push { ahead: 3 }
    );
}

#[test]
fn t5_sync_ahead_only_is_push_even_is_idle() {
    assert_eq!(
        github_sync_plan(PublishNeed::PushExisting, false, false, 2, 0, None),
        GithubSyncNeed::Push { ahead: 2 }
    );
    assert_eq!(
        github_sync_plan(PublishNeed::PushExisting, false, false, 0, 0, None),
        GithubSyncNeed::Idle
    );
    assert_eq!(
        github_sync_plan(PublishNeed::SignInFirst, false, false, 0, 0, None),
        GithubSyncNeed::Idle
    );
    assert_eq!(
        github_sync_plan(PublishNeed::RefuseUnborn, false, false, 1, 0, None),
        GithubSyncNeed::Push { ahead: 1 }
    );
    assert_eq!(
        github_sync_plan(PublishNeed::RefuseOtherOwner, false, true, 0, 0, None),
        GithubSyncNeed::Idle
    );
    assert_eq!(
        shared_primary_label(GithubSyncNeed::Push { ahead: 1 }, 0, 0),
        "Push 1 Commit"
    );
    assert_eq!(
        shared_primary_label(GithubSyncNeed::Idle, 9, 4),
        "All commits Pushed"
    );
}

#[test]
fn shared_panel_prefers_sync_over_a_stale_archive() {
    let mut facts = RepoPanelFacts {
        has_worktree: true,
        is_open: true,
        offer: RepositoryRemoteOffer::PullPush,
        linked: true,
        cloud_only: false,
        head_born: true,
        sync: Some(GithubSyncNeed::Idle),
        ahead: 0,
        behind: 0,
        signed_in: true,
        inflight: RepoInflight::Idle,
        archive: Some(crate::pack::manifest::ArchiveFreshness::OutOfDate),
        archive_offer: Some(crate::pack::manifest::ARCHIVE_UPDATE_LABEL),
        about_fetching: false,
        work: None,
    };
    let out = repo_panel_view(&facts).primary;
    assert_eq!(out.label, crate::pack::manifest::ARCHIVE_UPDATE_LABEL);
    assert_eq!(out.action, RepoPanelAction::UpdateArchive);
    assert!(out.suggested);
    facts.archive = Some(crate::pack::manifest::ArchiveFreshness::NotArchived);
    facts.archive_offer = Some(crate::pack::manifest::ARCHIVE_FIRST_LABEL);
    let missing = repo_panel_view(&facts).primary;
    assert_eq!(missing.label, crate::pack::manifest::ARCHIVE_FIRST_LABEL);
    assert_eq!(missing.action, RepoPanelAction::Archive);
    facts.archive_offer = None;
    let current = repo_panel_view(&facts).primary;
    assert_eq!(current.label, "All commits Pushed");
    assert!(!current.suggested);
    facts.sync = Some(GithubSyncNeed::Push { ahead: 2 });
    facts.ahead = 2;
    facts.archive = Some(crate::pack::manifest::ArchiveFreshness::OutOfDate);
    facts.archive_offer = Some(crate::pack::manifest::ARCHIVE_UPDATE_LABEL);
    let push = repo_panel_view(&facts).primary;
    assert_eq!(push.label, "Push 2 Commits");
    assert_eq!(push.action, RepoPanelAction::Push);
    assert!(push.suggested);
    facts.offer = RepositoryRemoteOffer::CreateAndPush;
    facts.linked = false;
    facts.sync = Some(GithubSyncNeed::Idle);
    facts.ahead = 0;
    facts.archive = Some(crate::pack::manifest::ArchiveFreshness::OutOfDate);
    facts.archive_offer = Some(crate::pack::manifest::ARCHIVE_UPDATE_LABEL);
    let local_update = repo_panel_view(&facts).primary;
    assert_eq!(
        local_update.label,
        crate::pack::manifest::ARCHIVE_UPDATE_LABEL
    );
    assert_eq!(local_update.action, RepoPanelAction::UpdateArchive);
    facts.archive = Some(crate::pack::manifest::ArchiveFreshness::NotArchived);
    facts.archive_offer = Some(crate::pack::manifest::ARCHIVE_FIRST_LABEL);
    let local_missing = repo_panel_view(&facts).primary;
    assert_eq!(local_missing.label, "Create & Push");
    assert_eq!(local_missing.action, RepoPanelAction::CreateAndPush);
    facts.archive_offer = None;
    let local_current = repo_panel_view(&facts).primary;
    assert_eq!(local_current.label, "Create & Push");
    facts.offer = RepositoryRemoteOffer::PullPush;
    facts.linked = true;
    facts.sync = Some(GithubSyncNeed::Conflicts);
    facts.archive = Some(crate::pack::manifest::ArchiveFreshness::OutOfDate);
    facts.archive_offer = Some(crate::pack::manifest::ARCHIVE_UPDATE_LABEL);
    let conflicts = repo_panel_view(&facts).primary;
    assert_eq!(conflicts.label, "Resolve conflicts");
    assert_eq!(conflicts.action, RepoPanelAction::ResolveConflicts);
    facts.sync = Some(GithubSyncNeed::Pull);
    facts.behind = 1;
    let pull = repo_panel_view(&facts).primary;
    assert_eq!(pull.label, "Pull 1 Commit");
    assert_eq!(pull.action, RepoPanelAction::Pull);
    facts.sync = Some(GithubSyncNeed::PullDirty);
    facts.behind = 0;
    facts.archive = Some(crate::pack::manifest::ArchiveFreshness::NotArchived);
    facts.archive_offer = Some(crate::pack::manifest::ARCHIVE_FIRST_LABEL);
    let dirty = repo_panel_view(&facts).primary;
    assert_eq!(dirty.label, "Pull");
    assert_eq!(dirty.action, RepoPanelAction::StageDirty);
    facts.sync = None;
    facts.inflight = RepoInflight::Checking;
    let checking = repo_panel_view(&facts).primary;
    assert_eq!(checking.label, "Checking for updates");
    assert!(!checking.suggested);
}

#[test]
fn t6_sync_catalog_fetch_pull_is_pull_current_is_idle() {
    assert_eq!(
        github_sync_plan(
            PublishNeed::PushExisting,
            false,
            false,
            0,
            0,
            Some(crate::git::CatalogUpdateNeed::Fetch),
        ),
        GithubSyncNeed::Pull
    );
    assert_eq!(
        github_sync_plan(
            PublishNeed::PushExisting,
            false,
            false,
            2,
            0,
            Some(crate::git::CatalogUpdateNeed::Pull),
        ),
        GithubSyncNeed::Pull
    );
    assert_eq!(
        github_sync_plan(
            PublishNeed::PushExisting,
            false,
            false,
            0,
            0,
            Some(crate::git::CatalogUpdateNeed::Current),
        ),
        GithubSyncNeed::Idle
    );
}

#[test]
fn t7_sync_check_and_pull_allowlists() {
    assert!(github_sync_check_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(github_sync_check_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_sync_check_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_sync_check_is_allowed(
        GithubNetworkReason::UserRefresh
    ));
    assert!(!github_sync_check_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
    assert!(!github_sync_check_is_allowed(GithubNetworkReason::Timer));
    assert!(!github_sync_check_is_allowed(
        GithubNetworkReason::ModeEnter
    ));
    assert!(!github_sync_check_is_allowed(GithubNetworkReason::OpenRepo));
    assert!(github_sync_pull_is_allowed(
        GithubNetworkReason::UserConfirm
    ));
    assert!(!github_sync_pull_is_allowed(
        GithubNetworkReason::UserAction
    ));
    assert!(!github_sync_pull_is_allowed(
        GithubNetworkReason::FirstEnter
    ));
    assert!(!github_sync_pull_is_allowed(
        GithubNetworkReason::PickerOpen
    ));
    assert!(!github_sync_pull_is_allowed(GithubNetworkReason::Timer));
    assert!(!github_sync_pull_is_allowed(GithubNetworkReason::ModeEnter));
    assert!(!github_sync_pull_is_allowed(GithubNetworkReason::OpenRepo));
}

#[test]
fn t8_sync_picker_open_and_mode_enter_stay_offline() {
    assert!(!github_picker_open_uses_transport());
    assert!(!github_mode_enter_uses_transport());
}

#[test]
fn certify_cargo_audit_does_not_fetch() {
    const CERTIFY: &str = include_str!("../build/certify.py");
    assert!(CERTIFY.contains("def cargo_audit_argv"));
    assert!(CERTIFY.contains("\"--no-fetch\""));
    assert!(CERTIFY.contains("run_cargo_audit("));
    assert!(!CERTIFY.contains("[\"cargo\", \"audit\"]"));
    assert!(!CERTIFY.contains("advisory-db.git"));
    let status = std::process::Command::new("python3")
        .arg("-m")
        .arg("unittest")
        .arg("discover")
        .arg("-s")
        .arg("src/build")
        .arg("-p")
        .arg("certify_tests.py")
        .status()
        .expect("python3 unittest");
    assert!(status.success(), "certify offline unittest failed");
}

const REFRESHED_ACCESS: &str = "ghu_refreshedaccesstoken1";
const REFRESHED_REFRESH: &str = "ghr_refreshedrefreshtoken1";
const SESSION_NOW: i64 = 1_700_000_000;

fn session_tokens(access: &str, refresh: Option<&str>, access_expires_at: Option<i64>) -> TokenSet {
    TokenSet {
        access_token: access.to_string(),
        refresh_token: refresh.map(str::to_owned),
        expires_in: Some(28800),
        refresh_token_expires_in: Some(15_811_200),
        token_type: Some("bearer".into()),
        access_expires_at,
        refresh_expires_at: None,
    }
}

fn refresh_grant_body(access: &str, refresh: &str) -> String {
    format!(
        r#"{{"access_token":"{access}","refresh_token":"{refresh}","expires_in":28800,"refresh_token_expires_in":15811200,"token_type":"bearer"}}"#
    )
}

struct SwapStore {
    first: TokenSet,
    later: TokenSet,
    loads: std::cell::Cell<u32>,
}

impl TokenStore for SwapStore {
    fn save(&mut self, tokens: &TokenSet) -> Result<(), GitHubError> {
        self.later = tokens.clone();
        Ok(())
    }

    fn load(&self) -> Result<Option<TokenSet>, GitHubError> {
        let seen = self.loads.get();
        self.loads.set(seen + 1);
        if seen == 0 {
            Ok(Some(self.first.clone()))
        } else {
            Ok(Some(self.later.clone()))
        }
    }

    fn delete(&mut self) -> Result<(), GitHubError> {
        Ok(())
    }
}

#[test]
fn stamp_token_deadlines_are_absolute_and_stable() {
    let mut issued = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), None);
    stamp_token_deadlines(&mut issued, SESSION_NOW);
    assert_eq!(issued.access_expires_at, Some(SESSION_NOW + 28800));
    assert_eq!(issued.refresh_expires_at, Some(SESSION_NOW + 15_811_200));
    issued.expires_in = Some(1);
    stamp_token_deadlines(&mut issued, SESSION_NOW + 50);
    assert_eq!(issued.access_expires_at, Some(SESSION_NOW + 28800));
    let mut open = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), None);
    open.expires_in = None;
    open.refresh_token_expires_in = None;
    stamp_token_deadlines(&mut open, SESSION_NOW);
    assert_eq!(open.access_expires_at, None);
    assert_eq!(open.refresh_expires_at, None);
}

#[test]
fn secret_json_round_trips_deadlines_and_old_payloads_load() {
    let old = format!(
        r#"{{"access_token":"{FIXTURE_ACCESS}","refresh_token":"{FIXTURE_REFRESH}","expires_in":28800}}"#
    );
    let parsed = parse_stored_token_set(&old).unwrap();
    assert_eq!(parsed.access_token, FIXTURE_ACCESS);
    assert_eq!(parsed.access_expires_at, None);
    assert_eq!(parsed.refresh_expires_at, None);
    let mut stamped = parsed;
    stamped.access_expires_at = Some(SESSION_NOW + 28800);
    stamped.refresh_expires_at = Some(SESSION_NOW + 15_811_200);
    let json = token_set_secret_json(&stamped).unwrap();
    let again = parse_stored_token_set(&json).unwrap();
    assert_eq!(again.access_expires_at, stamped.access_expires_at);
    assert_eq!(again.refresh_expires_at, stamped.refresh_expires_at);
    assert_eq!(again.refresh_token.as_deref(), Some(FIXTURE_REFRESH));
    let debug = format!("{again:?}");
    assert!(!debug.contains(FIXTURE_ACCESS));
    assert!(!debug.contains(FIXTURE_REFRESH));
    assert!(!debug.contains("ghu_"));
    assert!(!debug.contains("ghr_"));
}

#[test]
fn access_expiry_uses_skew_and_a_missing_deadline_is_not_expired() {
    let open = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), None);
    assert!(!github_access_is_expired(&open, SESSION_NOW));
    let deadline = SESSION_NOW + 1_000;
    let due = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), Some(deadline));
    assert!(!github_access_is_expired(&due, deadline - 121));
    assert!(github_access_is_expired(&due, deadline - 120));
    assert!(!github_refresh_token_is_usable(
        "ghu_testaccesstokenfixture"
    ));
    assert!(github_refresh_token_is_usable(FIXTURE_REFRESH));
    assert!(!github_refresh_token_is_usable("ghr_short"));
}

#[test]
fn github_refresh_allow_is_explicit_actions_only() {
    for reason in [
        GithubNetworkReason::UserConfirm,
        GithubNetworkReason::UserAction,
        GithubNetworkReason::UserRefresh,
        GithubNetworkReason::SignIn,
        GithubNetworkReason::FirstEnter,
    ] {
        assert!(github_refresh_is_allowed(reason), "{reason:?}");
    }
    for reason in [
        GithubNetworkReason::OpenRepo,
        GithubNetworkReason::Timer,
        GithubNetworkReason::ModeEnter,
        GithubNetworkReason::PickerOpen,
    ] {
        assert!(!github_refresh_is_allowed(reason), "{reason:?}");
    }
}

#[test]
fn prepare_skips_refresh_until_the_access_token_is_due() {
    let now = SESSION_NOW;
    let mut store = MemoryTokenStore::new();
    let tokens = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), Some(now + 10_000));
    store.save(&tokens).unwrap();
    let transport = MockTransport::script(vec![]);
    let loaded = prepare_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        GithubNetworkReason::UserAction,
        now,
    )
    .unwrap()
    .unwrap();
    assert_eq!(loaded.access_token, FIXTURE_ACCESS);
    assert!(transport.posts.borrow().is_empty());

    let mut expired = tokens;
    expired.access_expires_at = Some(now - 10);
    store.save(&expired).unwrap();
    let held = prepare_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        GithubNetworkReason::Timer,
        now,
    )
    .unwrap()
    .unwrap();
    assert_eq!(held.access_token, FIXTURE_ACCESS);
    assert!(transport.posts.borrow().is_empty());
    for reason in [
        GithubNetworkReason::ModeEnter,
        GithubNetworkReason::OpenRepo,
        GithubNetworkReason::PickerOpen,
    ] {
        let again = prepare_github_session(&mut store, &transport, TEST_CLIENT_ID, reason, now)
            .unwrap()
            .unwrap();
        assert_eq!(again.access_token, FIXTURE_ACCESS);
    }
    assert!(transport.posts.borrow().is_empty());
}

#[test]
fn prepare_refreshes_an_expired_or_corrupt_access_token_once() {
    let now = SESSION_NOW;
    let body = refresh_grant_body(REFRESHED_ACCESS, REFRESHED_REFRESH);
    let transport = MockTransport::json(200, &body);
    let mut store = MemoryTokenStore::new();
    let expired = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), Some(now - 10));
    store.save(&expired).unwrap();
    let fresh = prepare_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        GithubNetworkReason::UserAction,
        now,
    )
    .unwrap()
    .unwrap();
    assert_eq!(fresh.access_token, REFRESHED_ACCESS);
    assert_eq!(fresh.refresh_token.as_deref(), Some(REFRESHED_REFRESH));
    assert_eq!(fresh.access_expires_at, Some(now + 28800));
    assert_eq!(fresh.refresh_expires_at, Some(now + 15_811_200));
    transport.assert_no_client_secret();
    let posts = transport.posts.borrow();
    assert_eq!(posts.len(), 1);
    assert_eq!(
        posts[0].fields,
        vec![
            ("grant_type".into(), REFRESH_GRANT_TYPE.into()),
            ("client_id".into(), TEST_CLIENT_ID.into()),
            ("refresh_token".into(), FIXTURE_REFRESH.into()),
        ]
    );
    drop(posts);
    assert_eq!(
        store.load().unwrap().unwrap().access_token,
        REFRESHED_ACCESS
    );
    let debug = format!("{fresh:?}");
    assert!(!debug.contains(REFRESHED_ACCESS));
    assert!(!debug.contains(REFRESHED_REFRESH));

    let corrupt = session_tokens(
        "ghp_classicpatfixturevalue",
        Some(FIXTURE_REFRESH),
        Some(now + 10_000),
    );
    assert!(github_saved_token_is_corrupt(&corrupt.access_token));
    assert!(!github_saved_session_is_unrecoverable(&corrupt));
    store.save(&corrupt).unwrap();
    let transport = MockTransport::json(200, &body);
    let repaired = prepare_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        GithubNetworkReason::UserConfirm,
        now,
    )
    .unwrap()
    .unwrap();
    assert_eq!(repaired.access_token, REFRESHED_ACCESS);
    assert_eq!(transport.posts.borrow().len(), 1);
}

#[test]
fn prepare_reports_session_invalid_when_refresh_cannot_run() {
    let now = SESSION_NOW;
    let mut store = MemoryTokenStore::new();
    let expired = session_tokens(FIXTURE_ACCESS, None, Some(now - 10));
    store.save(&expired).unwrap();
    let transport = MockTransport::script(vec![]);
    let err = prepare_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        GithubNetworkReason::UserAction,
        now,
    )
    .unwrap_err();
    assert_eq!(err, GitHubError::SessionInvalid);
    assert!(transport.posts.borrow().is_empty());
    assert_eq!(store.load().unwrap().unwrap().access_token, FIXTURE_ACCESS);

    let dead = session_tokens(
        "not-a-github-token!!!!",
        Some("not-a-refresh"),
        Some(now - 10),
    );
    assert!(github_saved_session_is_unrecoverable(&dead));
    store.save(&dead).unwrap();
    let err = prepare_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        GithubNetworkReason::SignIn,
        now,
    )
    .unwrap_err();
    assert_eq!(err, GitHubError::SessionInvalid);
}

#[test]
fn renew_reuses_a_token_another_caller_already_saved() {
    let now = SESSION_NOW;
    let old = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), Some(now - 10));
    let newer = session_tokens(
        REFRESHED_ACCESS,
        Some(REFRESHED_REFRESH),
        Some(now + 10_000),
    );
    let transport = MockTransport::json(400, r#"{"error":"bad_refresh_token"}"#);
    let mut store = SwapStore {
        first: old.clone(),
        later: newer.clone(),
        loads: std::cell::Cell::new(0),
    };
    let kept = renew_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        now,
        Some(FIXTURE_ACCESS),
    )
    .unwrap();
    assert_eq!(kept.access_token, REFRESHED_ACCESS);
    assert_eq!(transport.posts.borrow().len(), 1);
    transport.assert_no_client_secret();

    let transport = MockTransport::script(vec![]);
    let mut store = SwapStore {
        first: newer,
        later: old.clone(),
        loads: std::cell::Cell::new(0),
    };
    let reused = renew_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        now,
        Some(FIXTURE_ACCESS),
    )
    .unwrap();
    assert_eq!(reused.access_token, REFRESHED_ACCESS);
    assert!(transport.posts.borrow().is_empty());

    let mut store = MemoryTokenStore::new();
    store.save(&old).unwrap();
    let transport = MockTransport::json(400, r#"{"error":"bad_refresh_token"}"#);
    let err = prepare_github_session(
        &mut store,
        &transport,
        TEST_CLIENT_ID,
        GithubNetworkReason::UserRefresh,
        now,
    )
    .unwrap_err();
    assert_eq!(err, GitHubError::SessionInvalid);
    assert_eq!(store.load().unwrap().unwrap().access_token, FIXTURE_ACCESS);
}

#[test]
fn https_git_refreshes_once_after_a_presented_token_is_rejected() {
    let now = SESSION_NOW;
    let mut store = MemoryTokenStore::new();
    let current = session_tokens(FIXTURE_ACCESS, Some(FIXTURE_REFRESH), Some(now + 10_000));
    store.save(&current).unwrap();
    let transport = MockTransport::json(
        200,
        &refresh_grant_body(REFRESHED_ACCESS, REFRESHED_REFRESH),
    );
    let mut calls = 0;
    let value = github_run_https_git(
        "https://github.com/acme/app.git",
        GithubNetworkReason::UserAction,
        TEST_CLIENT_ID,
        now,
        &mut store,
        &transport,
        |auth| {
            calls += 1;
            let password = auth.expect("presented").password().to_string();
            if calls == 1 {
                assert_eq!(password, FIXTURE_ACCESS);
                Err("unexpected HTTP status code: 401".into())
            } else {
                assert_eq!(password, REFRESHED_ACCESS);
                Ok("pulled")
            }
        },
    )
    .unwrap();
    assert_eq!(value, "pulled");
    assert_eq!(calls, 2);
    assert_eq!(transport.posts.borrow().len(), 1);
    transport.assert_no_client_secret();
    assert_eq!(
        store.load().unwrap().unwrap().access_token,
        REFRESHED_ACCESS
    );

    let transport = MockTransport::json(400, r#"{"error":"bad_refresh_token"}"#);
    let mut calls = 0;
    let err = github_run_https_git(
        "https://github.com/acme/app.git",
        GithubNetworkReason::UserConfirm,
        TEST_CLIENT_ID,
        now,
        &mut store,
        &transport,
        |auth| -> Result<(), String> {
            calls += 1;
            assert!(auth.is_some());
            Err("too many redirects or authentication replays".into())
        },
    )
    .unwrap_err();
    assert_eq!(err, GithubHttpsGitError::SessionInvalid);
    assert_eq!(calls, 1);
    assert_eq!(
        store.load().unwrap().unwrap().access_token,
        REFRESHED_ACCESS
    );
}

#[test]
fn https_git_does_not_treat_a_missing_token_as_a_dead_session() {
    let transport = MockTransport::script(vec![]);
    let mut store = MemoryTokenStore::new();
    let mut saw_auth = false;
    let err = github_run_https_git(
        "https://github.com/acme/app.git",
        GithubNetworkReason::UserAction,
        TEST_CLIENT_ID,
        SESSION_NOW,
        &mut store,
        &transport,
        |auth| -> Result<(), String> {
            saw_auth = auth.is_some();
            Err("remote authentication required but no callback set".into())
        },
    )
    .unwrap_err();
    assert!(!saw_auth);
    assert_eq!(
        err,
        GithubHttpsGitError::Other("remote authentication required but no callback set".into())
    );
    assert!(transport.posts.borrow().is_empty());

    let mut store = MemoryTokenStore::new();
    let expired = session_tokens(
        FIXTURE_ACCESS,
        Some(FIXTURE_REFRESH),
        Some(SESSION_NOW - 10),
    );
    store.save(&expired).unwrap();
    github_run_https_git(
        "git@github.com:acme/app.git",
        GithubNetworkReason::UserAction,
        TEST_CLIENT_ID,
        SESSION_NOW,
        &mut store,
        &transport,
        |auth| {
            assert!(auth.is_none());
            Ok(())
        },
    )
    .unwrap();
    assert!(transport.posts.borrow().is_empty());
    assert_eq!(store.load().unwrap().unwrap().access_token, FIXTURE_ACCESS);

    let mut called = false;
    let err = github_run_https_git(
        "https://github.com/acme/app.git",
        GithubNetworkReason::ModeEnter,
        TEST_CLIENT_ID,
        SESSION_NOW,
        &mut store,
        &transport,
        |_auth| {
            called = true;
            Ok("offline")
        },
    )
    .unwrap();
    assert!(called);
    assert_eq!(err, "offline");
    assert!(transport.posts.borrow().is_empty());
}

#[test]
fn https_git_second_rejection_or_failed_refresh_stays_one_retry() {
    let now = SESSION_NOW;
    let mut store = MemoryTokenStore::new();
    store
        .save(&session_tokens(
            FIXTURE_ACCESS,
            Some(FIXTURE_REFRESH),
            Some(now + 10_000),
        ))
        .unwrap();
    let transport = MockTransport::json(
        200,
        &refresh_grant_body(REFRESHED_ACCESS, REFRESHED_REFRESH),
    );
    let mut calls = 0;
    let err = github_run_https_git(
        "https://github.com/acme/app.git",
        GithubNetworkReason::UserAction,
        TEST_CLIENT_ID,
        now,
        &mut store,
        &transport,
        |_auth| -> Result<(), String> {
            calls += 1;
            Err("Bad credentials".into())
        },
    )
    .unwrap_err();
    assert_eq!(err, GithubHttpsGitError::SessionInvalid);
    assert_eq!(calls, 2);

    store
        .save(&session_tokens(
            FIXTURE_ACCESS,
            Some(FIXTURE_REFRESH),
            Some(now + 10_000),
        ))
        .unwrap();
    let transport = MockTransport::script(vec![]);
    let mut calls = 0;
    let err = github_run_https_git(
        "https://github.com/acme/app.git",
        GithubNetworkReason::UserAction,
        TEST_CLIENT_ID,
        now,
        &mut store,
        &transport,
        |_auth| -> Result<(), String> {
            calls += 1;
            Err("unexpected HTTP status code: 401".into())
        },
    )
    .unwrap_err();
    match err {
        GithubHttpsGitError::Other(message) => {
            assert!(message.contains("no scripted response"));
            assert!(!message.contains(FIXTURE_ACCESS));
            assert!(!message.contains(FIXTURE_REFRESH));
        }
        GithubHttpsGitError::SessionInvalid => panic!("transport failure is not a dead session"),
    }
    assert_eq!(calls, 1);
    assert_eq!(store.load().unwrap().unwrap().access_token, FIXTURE_ACCESS);
}

struct FakeLookup {
    response: Result<AnonResponse, GitHubError>,
    urls: RefCell<Vec<String>>,
}

impl FakeLookup {
    fn answer(status: u16, remaining: Option<u64>, body: &str) -> Self {
        Self {
            response: Ok(AnonResponse {
                status,
                rate_limit_remaining: remaining,
                body: body.to_string(),
            }),
            urls: RefCell::new(Vec::new()),
        }
    }
}

impl AnonymousLookup for FakeLookup {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.urls.borrow_mut().push(url.to_string());
        self.response.clone()
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

fn acme_app() -> GithubRepoRef {
    GithubRepoRef {
        owner: "acme".into(),
        name: "app".into(),
    }
}

#[test]
fn clone_url_parser_accepts_https_forms() {
    for line in [
        "https://github.com/acme/app",
        "https://github.com/acme/app.git",
        "https://github.com/acme/app/",
        "  https://GitHub.com/acme/app  ",
        "https://www.github.com/acme/app",
    ] {
        assert_eq!(parse_clone_url(line), Ok(acme_app()), "{line}");
    }
}

#[test]
fn url_parser_rejects_ssh_forms() {
    for line in [
        "git@github.com:acme/app.git",
        "ssh://git@github.com/acme/app",
        "ssh://github.com/acme/app",
    ] {
        assert_eq!(
            parse_clone_url(line),
            Err(CloneLineProblem::NotGithubUrl),
            "{line}"
        );
    }
}

#[test]
fn url_parser_rejects_lookalikes() {
    for line in [
        "https://github.com.evil/acme/app",
        "https://user@github.com@evil/acme/app",
        "https://x-access-token:ghu_x@github.com/acme/app",
        "https://github.com/acme/%2e%2e",
        "https://github.com/../app",
        "https://github.com:443/acme/app",
        "git://github.com/acme/app",
        "http://github.com/acme/app",
        "file:///tmp/acme/app",
        "https://gitlab.com/acme/app",
        "https://github.com/acme",
        "https://github.com/acme/app/tree/main",
        "https://github.com/acme/app?tab=readme",
        "https://github.com/acme/app#readme",
        "https://github.com/acme/a pp",
        "https://github.com/acme\\app",
        "acme/app",
        "github.com/acme/app",
    ] {
        assert_eq!(
            parse_clone_url(line),
            Err(CloneLineProblem::NotGithubUrl),
            "{line}"
        );
    }
}

#[test]
fn clone_lines_keep_numbers_and_skip_blanks() {
    let lines = parse_clone_lines("https://github.com/acme/app\n\n  \nnot a url\n");
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], (1, Ok(acme_app())));
    assert_eq!(lines[1], (4, Err(CloneLineProblem::NotGithubUrl)));
}

#[test]
fn clone_error_line_copy_matches_l171() {
    let url = CloneLineProblem::NotGithubUrl;
    let public = CloneLineProblem::NotPublic;
    assert_eq!(
        clone_lines_error_copy(&[2], url).as_deref(),
        Some("Line 2 is not a GitHub repository URL.")
    );
    assert_eq!(
        clone_lines_error_copy(&[2, 4], url).as_deref(),
        Some("Lines 2 and 4 are not GitHub repository URLs.")
    );
    assert_eq!(
        clone_lines_error_copy(&[3], public).as_deref(),
        Some("Line 3 can't be found or isn't public.")
    );
    assert_eq!(
        clone_lines_error_copy(&[3, 5], public).as_deref(),
        Some("Lines 3 and 5 can't be found or aren't public.")
    );
    assert_eq!(
        clone_lines_error_copy(&[2, 4, 5], public).as_deref(),
        Some("Lines 2, 4 and 5 can't be found or aren't public.")
    );
    assert_eq!(
        clone_lines_error_copy(&[2, 4, 5], url).as_deref(),
        Some("Lines 2, 4 and 5 are not GitHub repository URLs.")
    );
    assert_eq!(clone_lines_error_copy(&[], url), None);
}

#[test]
fn public_check_is_anonymous_and_maps_statuses() {
    let public = FakeLookup::answer(200, Some(59), r#"{"full_name":"acme/app","private":false}"#);
    assert_eq!(
        check_public(&public, &acme_app()),
        PublicCheck::Public(acme_app())
    );
    assert_eq!(
        public.urls.borrow().as_slice(),
        ["https://api.github.com/repos/acme/app"]
    );
    for status in [401, 403, 404] {
        let lookup = FakeLookup::answer(status, Some(50), "{}");
        assert_eq!(
            check_public(&lookup, &acme_app()),
            PublicCheck::NotPublic,
            "{status}"
        );
    }
    let odd = FakeLookup::answer(500, Some(50), "{}");
    assert!(matches!(
        check_public(&odd, &acme_app()),
        PublicCheck::Unreachable(_)
    ));
    let down = FakeLookup {
        response: Err(GitHubError::Transport("offline".into())),
        urls: RefCell::new(Vec::new()),
    };
    assert!(matches!(
        check_public(&down, &acme_app()),
        PublicCheck::Unreachable(_)
    ));
}

#[test]
fn public_check_rate_limited_reports_clearly() {
    for status in [403, 429] {
        let lookup =
            FakeLookup::answer(status, Some(0), r#"{"message":"API rate limit exceeded"}"#);
        assert_eq!(
            check_public(&lookup, &acme_app()),
            PublicCheck::RateLimited,
            "{status}"
        );
    }
}

#[test]
fn renamed_source_records_canonical_slug() {
    let lookup = FakeLookup::answer(
        200,
        Some(58),
        r#"{"full_name":"acme-org/app-two","private":false}"#,
    );
    assert_eq!(
        check_public(&lookup, &acme_app()),
        PublicCheck::Public(GithubRepoRef {
            owner: "acme-org".into(),
            name: "app-two".into(),
        })
    );
    let private = FakeLookup::answer(200, Some(58), r#"{"full_name":"acme/app","private":true}"#);
    assert!(matches!(
        check_public(&private, &acme_app()),
        PublicCheck::Unreachable(_)
    ));
}

#[test]
fn anonymous_about_reads_description_and_stars() {
    let public = FakeLookup::answer(
        200,
        Some(59),
        r#"{"full_name":"acme/app","private":false,"description":"Demo","stargazers_count":12}"#,
    );
    assert_eq!(
        anonymous_about(&public, &acme_app()),
        (Some("Demo".to_string()), Some(12))
    );
    assert_eq!(
        public.urls.borrow().as_slice(),
        ["https://api.github.com/repos/acme/app"]
    );
    let blank = FakeLookup::answer(
        200,
        Some(59),
        r#"{"description":null,"stargazers_count":0}"#,
    );
    assert_eq!(
        anonymous_about(&blank, &acme_app()),
        (Some(String::new()), Some(0)),
        "a null About is stored empty"
    );
    let limited = FakeLookup::answer(403, Some(0), r#"{"message":"API rate limit exceeded"}"#);
    assert_eq!(anonymous_about(&limited, &acme_app()), (None, None));
    let gone = FakeLookup::answer(404, Some(50), "{}");
    assert_eq!(anonymous_about(&gone, &acme_app()), (None, None));
}
