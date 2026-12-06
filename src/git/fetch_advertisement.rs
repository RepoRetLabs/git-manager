//! Fetch and inspect the same connection without `git2::Remote::list`.

use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use libgit2_sys as raw;

use super::remote::{git_authenticator, HttpsPlaintextAuth};

const MAX_ADVERTISED_REFS: usize = 1_000_000;

type Credentials<'a> =
    dyn FnMut(&str, Option<&str>, git2::CredentialType) -> Result<git2::Cred, git2::Error> + 'a;

struct Payload<'a> {
    credentials: &'a mut Credentials<'a>,
}

extern "C" fn credentials_callback(
    out: *mut *mut raw::git_cred,
    url: *const c_char,
    username: *const c_char,
    allowed: c_uint,
    payload: *mut c_void,
) -> c_int {
    // A panic must not unwind through libgit2's C frames.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        if out.is_null() || url.is_null() || payload.is_null() {
            return raw::GIT_ERROR as c_int;
        }
        *out = ptr::null_mut();
        let Ok(url) = CStr::from_ptr(url).to_str() else {
            return raw::GIT_PASSTHROUGH as c_int;
        };
        let username = if username.is_null() {
            None
        } else {
            match CStr::from_ptr(username).to_str() {
                Ok(username) => Some(username),
                Err(_) => return raw::GIT_PASSTHROUGH as c_int,
            }
        };
        let payload = &mut *payload.cast::<Payload<'_>>();
        let allowed_types = git2::CredentialType::from_bits_truncate(allowed);
        match (payload.credentials)(url, username, allowed_types) {
            Ok(credential) if allowed & (credential.credtype() as c_uint) != 0 => {
                *out = credential.unwrap();
                0
            }
            Ok(_) => raw::GIT_PASSTHROUGH as c_int,
            Err(error) => {
                let message = CString::new(error.message())
                    .unwrap_or_else(|_| CString::new("credential callback failed").unwrap());
                raw::git_error_set_str(error.raw_class() as c_int, message.as_ptr());
                error.raw_code() as c_int
            }
        }
    }));
    match result {
        Ok(code) => code,
        Err(_) => {
            // SAFETY: this is a fixed, NUL-terminated diagnostic.
            unsafe {
                raw::git_error_set_str(
                    raw::GIT_ERROR_CALLBACK as c_int,
                    c"credential callback panicked".as_ptr(),
                );
            }
            raw::GIT_ERROR as c_int
        }
    }
}

struct RawRepository(*mut raw::git_repository);

impl Drop for RawRepository {
    fn drop(&mut self) {
        // SAFETY: the pointer was returned by git_repository_open.
        unsafe { raw::git_repository_free(self.0) }
    }
}

struct RawRemote(*mut raw::git_remote);

impl Drop for RawRemote {
    fn drop(&mut self) {
        // SAFETY: the pointer was returned by git_remote_lookup.
        unsafe { raw::git_remote_free(self.0) }
    }
}

fn checked(code: c_int) -> Result<(), git2::Error> {
    if code < 0 {
        Err(git2::Error::last_error(code))
    } else {
        Ok(())
    }
}

/// Return an advisory exact-branch advertisement from this fetch, if available.
pub(super) fn fetch(
    path: &Path,
    remote_name: &str,
    source_ref: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<Option<git2::Oid>, git2::Error> {
    let repo = super::open_repository(path)?;
    let lock = super::repair_journal::lock_sync_operation(&repo, "fetch")?;
    super::require_no_repair_journal(&repo)?;
    let config = repo.config()?;
    let auth = git_authenticator(https_auth);
    let mut credentials = auth.credentials(&config);
    let mut payload = Payload {
        credentials: &mut credentials,
    };
    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| git2::Error::from_str("repository path contains NUL"))?;
    let name =
        CString::new(remote_name).map_err(|_| git2::Error::from_str("remote name contains NUL"))?;
    let mut raw_repo = ptr::null_mut();
    // SAFETY: path is a NUL-terminated string and raw_repo is an output pointer.
    checked(unsafe { raw::git_repository_open(&mut raw_repo, path.as_ptr()) })?;
    let raw_repo = RawRepository(raw_repo);
    let mut raw_remote = ptr::null_mut();
    // SAFETY: raw_repo is live, name is NUL-terminated and raw_remote is writable.
    checked(unsafe { raw::git_remote_lookup(&mut raw_remote, raw_repo.0, name.as_ptr()) })?;
    let raw_remote = RawRemote(raw_remote);
    let mut options = MaybeUninit::<raw::git_fetch_options>::uninit();
    // SAFETY: libgit2 initializes options for version 1 before it is read.
    checked(unsafe { raw::git_fetch_init_options(options.as_mut_ptr(), 1) })?;
    // SAFETY: the successful initialization above populated the structure.
    let mut options = unsafe { options.assume_init() };
    options.follow_redirects = raw::GIT_REMOTE_REDIRECT_NONE;
    options.callbacks.credentials = Some(credentials_callback);
    options.callbacks.payload = (&mut payload as *mut Payload<'_>).cast();
    let refspecs = raw::git_strarray {
        strings: ptr::null_mut(),
        count: 0,
    };
    // SAFETY: all inputs and callback payload stay live until the synchronous fetch returns.
    checked(unsafe { raw::git_remote_fetch(raw_remote.0, &refspecs, &options, ptr::null()) })?;
    let mut heads = ptr::null_mut();
    let mut count = 0;
    // SAFETY: raw_remote is live and the output pointers are writable.
    if unsafe { raw::git_remote_ls(&mut heads, &mut count, raw_remote.0) } < 0 {
        super::repair_journal::verify_sync_lock(
            lock.as_ref(),
            &repo,
            "fetch may have updated local references",
        )?;
        return Ok(None);
    }
    // SAFETY: libgit2 owns the returned array and heads until the remote is freed.
    let advertised = unsafe { advertised_branch(heads, count, source_ref) }?;
    super::repair_journal::verify_sync_lock(
        lock.as_ref(),
        &repo,
        "fetch may have updated local references",
    )?;
    Ok(advertised)
}

/// # Safety
/// Non-null entries must point to live libgit2 heads with NUL-terminated names;
/// a non-null array must contain at least `count` entries.
unsafe fn advertised_branch(
    heads: *mut *const raw::git_remote_head,
    count: usize,
    source_ref: &str,
) -> Result<Option<git2::Oid>, git2::Error> {
    if count == 0 || count > MAX_ADVERTISED_REFS || heads.is_null() {
        return Ok(None);
    }
    let mut found = None;
    for index in 0..count {
        // SAFETY: guaranteed by the caller.
        let head = unsafe { *heads.add(index) };
        if head.is_null() {
            return Ok(None);
        }
        // SAFETY: guaranteed by the caller.
        let name = unsafe { (*head).name };
        if name.is_null() {
            return Ok(None);
        }
        // Compare bytes: other advertised names need not be UTF-8.
        if unsafe { CStr::from_ptr(name) }.to_bytes() == source_ref.as_bytes() {
            if found.is_some() {
                return Ok(None);
            }
            // SAFETY: guaranteed by the caller.
            found = Some(git2::Oid::from_bytes(unsafe { &(*head).oid.id })?);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::os::unix::ffi::OsStringExt;

    fn local_remote() -> (tempfile::TempDir, git2::Repository, git2::Repository) {
        let temp = tempfile::tempdir().expect("tempdir");
        let source = git2::Repository::init_bare(temp.path().join("source.git")).expect("source");
        let destination =
            git2::Repository::init(temp.path().join("destination")).expect("destination");
        destination
            .remote("origin", source.path().to_str().expect("path"))
            .expect("remote");
        (temp, source, destination)
    }

    fn source_commit(source: &git2::Repository) -> git2::Oid {
        let tree_id = source
            .treebuilder(None)
            .expect("treebuilder")
            .write()
            .expect("tree");
        let tree = source.find_tree(tree_id).expect("tree");
        let signature = git2::Signature::now("Test", "test@example.invalid").expect("signature");
        source
            .commit(
                Some("refs/heads/main"),
                &signature,
                &signature,
                "test",
                &tree,
                &[],
            )
            .expect("commit")
    }

    #[test]
    fn fetch_advertisement_handles_empty_and_missing_branch() {
        let (_temp, source, destination) = local_remote();
        let path = destination.workdir().expect("workdir");
        assert_eq!(
            fetch(path, "origin", "refs/heads/main", None).unwrap(),
            None
        );
        source_commit(&source);
        assert_eq!(
            fetch(path, "origin", "refs/heads/missing", None).unwrap(),
            None
        );
    }

    #[test]
    fn fetch_advertisement_accepts_non_utf8_unrelated_ref() {
        let (_temp, source, destination) = local_remote();
        let oid = source_commit(&source);
        let name = std::ffi::OsString::from_vec(b"invalid-\xff".to_vec());
        fs::write(
            source.path().join("refs/heads").join(name),
            format!("{oid}\n"),
        )
        .expect("non-UTF-8 ref");
        assert_eq!(
            fetch(
                destination.workdir().expect("workdir"),
                "origin",
                "refs/heads/main",
                None
            )
            .expect("fetch"),
            Some(oid)
        );
    }

    #[test]
    fn fetch_advertisement_refuses_duplicate_or_invalid_entries() {
        let name = c"refs/heads/main";
        let head = raw::git_remote_head {
            local: 0,
            oid: raw::git_oid { id: [7; 20] },
            loid: raw::git_oid { id: [0; 20] },
            name: name.as_ptr().cast_mut(),
            symref_target: ptr::null_mut(),
        };
        let mut duplicate = [&head as *const _, &head as *const _];
        let mut invalid = [ptr::null()];
        // SAFETY: the arrays and their non-null heads and names outlive these calls.
        unsafe {
            assert_eq!(
                advertised_branch(duplicate.as_mut_ptr(), duplicate.len(), "refs/heads/main")
                    .unwrap(),
                None
            );
            assert_eq!(
                advertised_branch(invalid.as_mut_ptr(), invalid.len(), "refs/heads/main").unwrap(),
                None
            );
            assert_eq!(
                advertised_branch(ptr::null_mut(), MAX_ADVERTISED_REFS + 1, "refs/heads/main")
                    .unwrap(),
                None
            );
        }
    }

    #[test]
    fn credential_callback_checks_types_and_propagates_errors() {
        let mut output = ptr::null_mut();
        let mut credentials = |url: &str, username: Option<&str>, allowed: git2::CredentialType| {
            assert_eq!(url, "https://example.invalid/repo");
            assert_eq!(username, Some("user"));
            assert!(allowed.contains(git2::CredentialType::USERNAME));
            git2::Cred::username("user")
        };
        let mut payload = Payload {
            credentials: &mut credentials,
        };
        let result = credentials_callback(
            &mut output,
            c"https://example.invalid/repo".as_ptr(),
            c"user".as_ptr(),
            raw::GIT_CREDTYPE_USERNAME as c_uint,
            (&mut payload as *mut Payload<'_>).cast(),
        );
        assert_eq!(result, 0);
        assert!(!output.is_null());
        // SAFETY: the successful callback transferred a credential to this test.
        unsafe { ((*output).free.expect("free"))(output) };

        let mut mismatch =
            |_: &str, _: Option<&str>, _: git2::CredentialType| git2::Cred::username("user");
        let mut payload = Payload {
            credentials: &mut mismatch,
        };
        let result = credentials_callback(
            &mut output,
            c"https://example.invalid/repo".as_ptr(),
            ptr::null(),
            raw::GIT_CREDTYPE_USERPASS_PLAINTEXT as c_uint,
            (&mut payload as *mut Payload<'_>).cast(),
        );
        assert_eq!(result, raw::GIT_PASSTHROUGH as c_int);
        assert!(output.is_null());

        let mut failure = |_: &str, _: Option<&str>, _: git2::CredentialType| {
            Err(git2::Error::from_str("synthetic authentication failure"))
        };
        let mut payload = Payload {
            credentials: &mut failure,
        };
        let result = credentials_callback(
            &mut output,
            c"https://example.invalid/repo".as_ptr(),
            ptr::null(),
            raw::GIT_CREDTYPE_USERNAME as c_uint,
            (&mut payload as *mut Payload<'_>).cast(),
        );
        assert!(result < 0);
        assert!(output.is_null());
        assert!(git2::Error::last_error(result)
            .message()
            .contains("synthetic authentication failure"));
    }

    #[test]
    fn credential_callback_uses_existing_github_authenticator() {
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = git2::Repository::init(temp.path()).expect("init");
        let config = repo.config().expect("config");
        let auth = git_authenticator(Some(&HttpsPlaintextAuth::github_oauth("synthetic-token")));
        let mut credentials = auth.credentials(&config);
        let mut payload = Payload {
            credentials: &mut credentials,
        };
        let mut output = ptr::null_mut();
        let result = credentials_callback(
            &mut output,
            c"https://github.com/example/repo".as_ptr(),
            ptr::null(),
            raw::GIT_CREDTYPE_USERPASS_PLAINTEXT as c_uint,
            (&mut payload as *mut Payload<'_>).cast(),
        );
        assert_eq!(result, 0);
        assert!(!output.is_null());
        // SAFETY: the successful callback transferred a credential to this test.
        unsafe {
            assert_ne!(raw::git_cred_has_username(output), 0);
            ((*output).free.expect("free"))(output);
        }
    }

    fn redirected_fetch(use_adapter: bool, redirect_host: &str) -> usize {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let redirect = format!(
            "http://{redirect_host}:{}/redirected.git/info/refs?service=git-upload-pack",
            address.port()
        );
        let server = std::thread::spawn(move || {
            let mut count = 0;
            for stream in listener.incoming() {
                let mut stream = stream.expect("accept");
                let mut request = Vec::new();
                let mut byte = [0; 1];
                while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).expect("read") == 1
                {
                    request.push(byte[0]);
                    assert!(request.len() < 8192, "oversized request");
                }
                if request.is_empty() {
                    break;
                }
                count += 1;
                if count == 1 {
                    write!(
                        stream,
                        "HTTP/1.1 302 Found\r\nLocation: {redirect}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .expect("redirect");
                } else {
                    stream
                        .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .expect("refuse");
                    break;
                }
            }
            count
        });
        let temp = tempfile::tempdir().expect("tempdir");
        let repo = git2::Repository::init(temp.path()).expect("init");
        repo.remote("origin", &format!("http://{address}/source.git"))
            .expect("remote");
        repo.config()
            .expect("config")
            .set_bool("http.followRedirects", false)
            .expect("redirect config");
        drop(repo);
        if use_adapter {
            fetch(temp.path(), "origin", "refs/heads/main", None).expect_err("403");
        } else {
            super::super::remote::fetch_remote(temp.path(), "origin", None).expect_err("403");
        }
        drop(TcpStream::connect(address));
        server.join().expect("server")
    }

    #[test]
    fn fetch_advertisement_refuses_offsite_redirect() {
        let existing = redirected_fetch(false, "localhost");
        let adapter = redirected_fetch(true, "localhost");
        assert_eq!(
            (existing, adapter),
            (2, 1),
            "same-fetch observation must refuse a redirect to another host"
        );
    }

    #[test]
    fn fetch_advertisement_allows_same_host_redirect() {
        assert_eq!(
            redirected_fetch(true, "127.0.0.1"),
            2,
            "same-host redirects remain permitted"
        );
    }
}
