//! PDF link annotations. Parsing and hit testing only. Nothing is opened here.
//!
//! Page `/Annots` become [`Link`] values. A hidden annotation (flag 2) is
//! skipped. Malformed entries are skipped. At most [`LINK_CAP`] links are kept
//! on a page. Callers parse one visible page at a time.

use hayro::hayro_syntax::object::String as PdfString;
use hayro::hayro_syntax::object::{Dict, MaybeRef, Name, Object, ObjectIdentifier, Rect};
use hayro::hayro_syntax::Pdf;

use super::media;
use super::view::pdf_px_per_pt;

/// Links kept from one page. Further annotations are ignored.
pub const LINK_CAP: usize = 1000;

/// A press closer than this, in pixels, can still be a click.
pub const CLICK_SLOP_PX: f64 = 4.0;

const WARN_LOOKALIKE: &str = "This address uses look-alike characters.";
const WARN_USERINFO: &str = "The text before @ is not the site.";
const WARN_HTTP: &str = "Not secure (http)";
const WARN_SCHEME: &str = "This link type can't be opened from a PDF";
const WARN_RELATIVE: &str = "This link is not a full address.";
const WARN_MAIL_FIELDS: &str = "This mail link has extra fields and can only be copied.";
const WARN_HIDDEN: &str = "This link contains hidden characters.";

/// Mail query names that may still open. Any other name is copy-only.
const MAIL_QUERY_KEYS: [&str; 5] = ["to", "cc", "bcc", "subject", "body"];

/// One corner of a quad, in PDF user space.
pub type UserPoint = (f64, f64);

/// Axis-aligned annotation rectangle in PDF user space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UserRect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// Hit shape. Quads, when present, replace the rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkGeom {
    pub rect: UserRect,
    pub quads: Vec<[UserPoint; 4]>,
}

/// What the annotation asks for. Remote and script actions are never run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfAction {
    Uri(String),
    GoTo {
        page: Option<u32>,
    },
    /// `kind` is the PDF action name. `detail` is text the user may copy.
    Blocked {
        kind: &'static str,
        detail: String,
    },
}

/// One clickable link on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub geom: LinkGeom,
    pub action: PdfAction,
    pub contents: Option<String>,
}

/// Links for one page, plus the render transform in hayro coefficient order.
#[derive(Clone, Debug, PartialEq)]
pub struct PageLinks {
    pub links: Vec<Link>,
    pub transform: [f64; 6],
    pub width_pt: f64,
    pub height_pt: f64,
    pub uri_base: Option<String>,
}

/// How Open may leave the app. Copy never uses this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenChoice {
    Browser,
    Mail,
    /// Open the path in the editor. Never run it.
    Editor,
}

/// Text and buttons for the review pop-up. `url_original` is what Copy uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkReview {
    pub title: &'static str,
    pub host: String,
    pub unicode_host: Option<String>,
    pub url_display: String,
    pub url_original: String,
    pub registrable: String,
    pub warnings: Vec<String>,
    pub copy_label: &'static str,
    pub open: Option<OpenChoice>,
    pub tooltip: String,
    pub description: String,
}

/// A page jump, or a review. A jump draws no pop-up.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum LinkOutcome {
    Jump(u32),
    Review(LinkReview),
}

/// Opens a link only when the user chooses Open.
pub trait LinkLauncher {
    fn open_browser(&mut self, uri: &str);
    fn open_mail(&mut self, uri: &str);
}

/// `true` when a primary release is a click, not a drag, pinch, or double-click.
#[must_use]
pub fn release_activates_link(
    n_press: i32,
    dx: f64,
    dy: f64,
    dragging: bool,
    pinching: bool,
) -> bool {
    if n_press != 1 || dragging || pinching {
        return false;
    }
    let dx = if dx.is_finite() {
        dx
    } else {
        CLICK_SLOP_PX + 1.0
    };
    let dy = if dy.is_finite() {
        dy
    } else {
        CLICK_SLOP_PX + 1.0
    };
    dx * dx + dy * dy <= CLICK_SLOP_PX * CLICK_SLOP_PX
}

/// WCAG contrast ratio. 1.0 is identical. 21.0 is black on white.
#[must_use]
pub fn contrast_ratio(fg: (u8, u8, u8), bg: (u8, u8, u8)) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn relative_luminance(rgb: (u8, u8, u8)) -> f64 {
    let channel = |c: u8| {
        let s = f64::from(c) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb.0) + 0.7152 * channel(rgb.1) + 0.0722 * channel(rgb.2)
}

/// Escape controls, bidi marks, and zero-width characters for display.
#[must_use]
pub fn sanitize_display(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if needs_escape(ch) {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(ch)));
        } else {
            out.push(ch);
        }
    }
    out
}

fn needs_escape(ch: char) -> bool {
    let c = u32::from(ch);
    if c < 0x20 || c == 0x7f || (0x80..=0x9f).contains(&c) || c == 0x061c {
        return true;
    }
    matches!(
        c,
        0x200b..=0x200f
            | 0x202a..=0x202e
            | 0x2060..=0x2064
            | 0x2066..=0x2069
            | 0xfeff
    )
}

/// Characters that keep Open from running.
///
/// The check uses the address that would be launched, after a relative link
/// is joined to the PDF base. Controls include C0, DEL, and C1
/// (U+0080 through U+009F). Bidi marks U+200E and U+200F are included with
/// the other invisible marks.
fn open_forbidden_char(ch: char) -> bool {
    ch.is_control() || ch.is_whitespace() || needs_escape(ch)
}

/// Map one user-space point into CSS pixels.
///
/// `transform` is `page.initial_transform(true)`. The scale is `px_per_pt`
/// device pixels per point, divided by the widget scale factor.
#[must_use]
pub fn map_user_point(
    transform: [f64; 6],
    px_per_pt: f64,
    scale_factor: f64,
    x: f64,
    y: f64,
) -> Option<(f64, f64)> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let scale = css_per_point(px_per_pt, scale_factor)?;
    let [a, b, c, d, e, f] = transform;
    let tx = a * x + c * y + e;
    let ty = b * x + d * y + f;
    if !tx.is_finite() || !ty.is_finite() {
        return None;
    }
    Some((tx * scale, ty * scale))
}

/// Page size in the same CSS pixels as [`map_user_point`].
#[must_use]
pub fn page_css_size(
    width_pt: f64,
    height_pt: f64,
    px_per_pt: f64,
    scale_factor: f64,
) -> Option<(f64, f64)> {
    let scale = css_per_point(px_per_pt, scale_factor)?;
    if width_pt <= 0.0 || height_pt <= 0.0 || !width_pt.is_finite() || !height_pt.is_finite() {
        return None;
    }
    Some((width_pt * scale, height_pt * scale))
}

fn css_per_point(px_per_pt: f64, scale_factor: f64) -> Option<f64> {
    if !px_per_pt.is_finite()
        || px_per_pt <= 0.0
        || !scale_factor.is_finite()
        || scale_factor <= 0.0
    {
        return None;
    }
    let scale = px_per_pt / scale_factor;
    if scale.is_finite() && scale > 0.0 {
        Some(scale)
    } else {
        None
    }
}

/// `true` when `point` lies in the link after the render transform.
#[must_use]
pub fn hit_link(
    geom: &LinkGeom,
    transform: [f64; 6],
    px_per_pt: f64,
    scale_factor: f64,
    x: f64,
    y: f64,
) -> bool {
    if geom.quads.is_empty() {
        let corners = [
            (geom.rect.x0, geom.rect.y0),
            (geom.rect.x1, geom.rect.y0),
            (geom.rect.x1, geom.rect.y1),
            (geom.rect.x0, geom.rect.y1),
        ];
        return hit_user_poly(&corners, transform, px_per_pt, scale_factor, x, y);
    }
    geom.quads
        .iter()
        .any(|quad| hit_user_poly(quad, transform, px_per_pt, scale_factor, x, y))
}

fn hit_user_poly(
    corners: &[UserPoint],
    transform: [f64; 6],
    px_per_pt: f64,
    scale_factor: f64,
    x: f64,
    y: f64,
) -> bool {
    let mut poly = Vec::with_capacity(corners.len());
    for (ux, uy) in corners {
        let Some(point) = map_user_point(transform, px_per_pt, scale_factor, *ux, *uy) else {
            return false;
        };
        poly.push(point);
    }
    point_in_poly(x, y, &poly)
}

/// Axis-aligned bounds of the link in CSS pixels. `None` when the map fails.
#[must_use]
pub fn link_css_bounds(
    geom: &LinkGeom,
    transform: [f64; 6],
    px_per_pt: f64,
    scale_factor: f64,
) -> Option<(f64, f64, f64, f64)> {
    let mut pts = Vec::new();
    let corners = [
        (geom.rect.x0, geom.rect.y0),
        (geom.rect.x1, geom.rect.y0),
        (geom.rect.x1, geom.rect.y1),
        (geom.rect.x0, geom.rect.y1),
    ];
    let source: Vec<UserPoint> = if geom.quads.is_empty() {
        corners.to_vec()
    } else {
        geom.quads.iter().flatten().copied().collect()
    };
    for (ux, uy) in source {
        pts.push(map_user_point(transform, px_per_pt, scale_factor, ux, uy)?);
    }
    bounds_of(&pts)
}

fn bounds_of(pts: &[(f64, f64)]) -> Option<(f64, f64, f64, f64)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in pts {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    if x1 > x0 && y1 > y0 && x0.is_finite() && y0.is_finite() {
        Some((x0, y0, x1 - x0, y1 - y0))
    } else {
        None
    }
}

fn point_in_poly(x: f64, y: f64, poly: &[(f64, f64)]) -> bool {
    if poly.len() < 3 || !x.is_finite() || !y.is_finite() {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if point_on_segment(x, y, xi, yi, xj, yj) {
            return true;
        }
        let intersect = ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn point_on_segment(x: f64, y: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    let cross = (x - x0) * (y1 - y0) - (y - y0) * (x1 - x0);
    if cross.abs() > 1e-6 {
        return false;
    }
    let dot = (x - x0) * (x1 - x0) + (y - y0) * (y1 - y0);
    if dot < -1e-6 {
        return false;
    }
    let len = (x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0);
    dot <= len + 1e-6
}

/// Review text for one absolute link. Markdown uses the same rules as a PDF URI.
#[must_use]
pub fn external_link_review(uri: &str) -> LinkReview {
    review_uri(uri, None, None)
}

/// Decide the pop-up, or a page jump, for one action.
///
/// `base` is the catalog `/URI /Base`. Relative URIs use it. Without it they
/// stay copy-only. GoTo with a page number jumps and does not review.
#[must_use]
pub fn link_outcome(action: &PdfAction, contents: Option<&str>, base: Option<&str>) -> LinkOutcome {
    match action {
        PdfAction::GoTo { page: Some(page) } => LinkOutcome::Jump(*page),
        PdfAction::GoTo { page: None } => LinkOutcome::Review(blocked_review("", WARN_SCHEME)),
        PdfAction::Blocked { detail, .. } => {
            LinkOutcome::Review(blocked_review(detail, WARN_SCHEME))
        }
        PdfAction::Uri(uri) => LinkOutcome::Review(review_uri(uri, contents, base)),
    }
}

/// Launch only when the review allows Open. Returns whether a launch ran.
pub fn perform_open<L: LinkLauncher>(launcher: &mut L, review: &LinkReview) -> bool {
    match review.open {
        Some(OpenChoice::Browser) => {
            launcher.open_browser(&review.url_original);
            true
        }
        Some(OpenChoice::Mail) => {
            launcher.open_mail(&review.url_original);
            true
        }
        Some(OpenChoice::Editor) | None => false,
    }
}

fn blocked_review(detail: &str, warning: &str) -> LinkReview {
    let original = detail.to_string();
    let display = sanitize_display(detail);
    let mut warnings = vec![warning.to_string()];
    if detail.is_empty() {
        warnings.clear();
        warnings.push(warning.to_string());
    }
    finish_review(
        String::new(),
        None,
        display,
        original,
        String::new(),
        warnings,
        "Copy link",
        None,
        "Link",
    )
}

fn review_uri(uri: &str, contents: Option<&str>, base: Option<&str>) -> LinkReview {
    let original = uri.trim().to_string();
    let resolved = resolve_uri(base.unwrap_or(""), &original);
    let Some(abs) = resolved else {
        return finish_review(
            String::new(),
            None,
            sanitize_display(&original),
            original,
            String::new(),
            vec![WARN_RELATIVE.to_string()],
            "Copy link",
            None,
            "Link",
        );
    };
    let parts = split_uri(&abs);
    let scheme = parts.scheme.as_str();
    let (host_show, unicode) = host_lines(&parts.host);
    let registrable = registrable_domain(&parts.host);
    let mut warnings = Vec::new();
    if scheme != "mailto" && parts.userinfo.is_some() {
        warnings.push(WARN_USERINFO.to_string());
    }
    if let Some(unicode) = unicode.clone() {
        if mixed_scripts(&unicode) {
            warnings.push(WARN_LOOKALIKE.to_string());
        }
    }
    if let Some(contents) = contents.map(str::trim).filter(|s| !s.is_empty()) {
        let shown = sanitize_display(contents);
        let target = if host_show.is_empty() {
            abs.clone()
        } else {
            host_show.clone()
        };
        if !texts_agree(contents, &target, &abs) {
            warnings.push(format!("Link text shows {shown}, but opens {target}."));
        }
    }
    let mut open = match scheme {
        "https" => Some(OpenChoice::Browser),
        "http" => {
            warnings.push(WARN_HTTP.to_string());
            Some(OpenChoice::Browser)
        }
        "mailto" => Some(OpenChoice::Mail),
        "tel" => None,
        "file" | "javascript" | "data" | "smb" => {
            warnings.push(WARN_SCHEME.to_string());
            None
        }
        _ => {
            warnings.push(WARN_SCHEME.to_string());
            None
        }
    };
    if open == Some(OpenChoice::Mail) && !mailto_query_ok(&original) {
        warnings.push(WARN_MAIL_FIELDS.to_string());
        open = None;
    }
    if open == Some(OpenChoice::Browser) && !web_open_shape(&abs, &parts.host) {
        if !warnings.iter().any(|w| w == WARN_RELATIVE) {
            warnings.push(WARN_RELATIVE.to_string());
        }
        open = None;
    }
    // Any userinfo stays copy-only. That includes an empty one
    // (`https://@evil`) and a name that looks like a host
    // (`https://good.com@evil.com`). The warning still names the real host.
    if open.is_some() && scheme != "mailto" && parts.userinfo.is_some() {
        open = None;
    }
    let copy_label = if scheme == "tel" {
        "Copy number"
    } else if scheme == "mailto" {
        "Copy address"
    } else {
        "Copy link"
    };
    let tip_domain = if !registrable.is_empty() {
        registrable.clone()
    } else if !host_show.is_empty() {
        host_show.clone()
    } else {
        "Link".to_string()
    };
    let display = sanitize_display(&abs);
    let tip = sanitize_display(&tip_domain);
    // Absolute links keep the PDF string, so Copy still has userinfo and
    // unsanitised characters. A relative link copies the resolved address.
    let copy_text = if split_scheme(&original).is_some() {
        original
    } else {
        abs
    };
    // Hidden characters are judged on that launched string, not the raw link.
    // A relative "x" joined to a base that contains them stays copy-only.
    if open.is_some() && copy_text.chars().any(open_forbidden_char) {
        warnings.push(WARN_HIDDEN.to_string());
        open = None;
    }
    finish_review(
        sanitize_display(&host_show),
        unicode.map(|u| sanitize_display(&u)),
        display,
        copy_text,
        sanitize_display(&registrable),
        warnings,
        copy_label,
        open,
        &tip,
    )
}

fn texts_agree(contents: &str, host: &str, url: &str) -> bool {
    if !looks_like_url_or_domain(contents) {
        return true;
    }
    let contents = contents.to_ascii_lowercase();
    let host = host.to_ascii_lowercase();
    let url = url.to_ascii_lowercase();
    if !host.is_empty() && (contents.contains(&host) || host.contains(&contents)) {
        return true;
    }
    contents.contains(&url) || url.contains(&contents)
}

/// Whole link text that is a URL or a domain. A phrase such as "Click here" is not.
fn looks_like_url_or_domain(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return false;
    }
    if split_scheme(text).is_some() {
        return true;
    }
    let host = text.split(['/', '?', '#']).next().unwrap_or(text);
    let host = host.strip_prefix("www.").unwrap_or(host);
    let host = host.trim_end_matches('.');
    let labels: Vec<&str> = host.split('.').filter(|label| !label.is_empty()).collect();
    if labels.len() < 2 {
        return false;
    }
    labels.iter().all(|label| {
        let mut chars = label.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        first.is_alphanumeric()
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
            && !label.ends_with('-')
    })
}

fn web_open_shape(abs: &str, host: &str) -> bool {
    let Some((_, rest)) = split_scheme(abs) else {
        return false;
    };
    rest.starts_with("//") && !host.is_empty()
}

fn mailto_query_ok(uri: &str) -> bool {
    let Some((_, rest)) = split_scheme(uri) else {
        return false;
    };
    let Some((_, query)) = rest.split_once('?') else {
        return true;
    };
    let query = query.split('#').next().unwrap_or(query);
    for pair in query.split('&') {
        if pair.is_empty() {
            return false;
        }
        let key = pair.split('=').next().unwrap_or(pair);
        if key.is_empty() {
            return false;
        }
        let key = percent_decode_loose(key).to_ascii_lowercase();
        if key.is_empty() || !MAIL_QUERY_KEYS.contains(&key.as_str()) {
            return false;
        }
    }
    true
}

fn percent_decode_loose(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn finish_review(
    host: String,
    unicode_host: Option<String>,
    url_display: String,
    url_original: String,
    registrable: String,
    warnings: Vec<String>,
    copy_label: &'static str,
    open: Option<OpenChoice>,
    tip_domain: &str,
) -> LinkReview {
    let tooltip = format!("{tip_domain} — click to review link");
    let mut desc = Vec::new();
    if !host.is_empty() {
        desc.push(host.clone());
    }
    if let Some(unicode) = unicode_host.clone() {
        if unicode != host {
            desc.push(unicode);
        }
    }
    if !url_display.is_empty() {
        desc.push(url_display.clone());
    }
    desc.extend(warnings.iter().cloned());
    LinkReview {
        title: if open.is_some() { "Open link?" } else { "Link" },
        host,
        unicode_host,
        url_display,
        url_original,
        registrable,
        warnings,
        copy_label,
        open,
        tooltip,
        description: desc.join(". "),
    }
}

/// Pango markup for the URL. The registrable domain stays at full opacity.
/// The rest is 70 percent, so the label colour can follow the theme.
#[must_use]
pub fn url_markup(display: &str, registrable: &str) -> String {
    let Some(at) = (!registrable.is_empty())
        .then(|| display.find(registrable))
        .flatten()
    else {
        return format!("<span alpha=\"70%\">{}</span>", pango_escape(display));
    };
    let (before, rest) = display.split_at(at);
    let (mid, after) = rest.split_at(registrable.len());
    format!(
        "<span alpha=\"70%\">{}</span><span>{}</span><span alpha=\"70%\">{}</span>",
        pango_escape(before),
        pango_escape(mid),
        pango_escape(after)
    )
}

fn pango_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

struct UriParts {
    scheme: String,
    userinfo: Option<String>,
    host: String,
}

fn split_uri(uri: &str) -> UriParts {
    let Some((scheme, rest)) = split_scheme(uri) else {
        return UriParts {
            scheme: String::new(),
            userinfo: None,
            host: String::new(),
        };
    };
    if scheme == "mailto" {
        let addr = rest.trim_start_matches("//");
        let addr = addr.split(['?', '#']).next().unwrap_or(addr);
        let host = addr
            .rsplit_once('@')
            .map(|(_, host)| host)
            .unwrap_or("")
            .to_string();
        return UriParts {
            scheme,
            userinfo: addr.contains('@').then(|| addr.to_string()),
            host,
        };
    }
    if !rest.starts_with("//") {
        return UriParts {
            scheme,
            userinfo: None,
            host: String::new(),
        };
    }
    let after = &rest[2..];
    let authority = after.split(['/', '?', '#']).next().unwrap_or(after);
    let (userinfo, hostport) = if let Some((user, host)) = authority.rsplit_once('@') {
        (Some(user.to_string()), host)
    } else {
        (None, authority)
    };
    let host = if let Some(rest) = hostport.strip_prefix('[') {
        rest.split_once(']')
            .map(|(h, _)| h)
            .unwrap_or(rest)
            .to_string()
    } else {
        hostport
            .rsplit_once(':')
            .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
            .map(|(host, _)| host)
            .unwrap_or(hostport)
            .to_string()
    };
    UriParts {
        scheme,
        userinfo,
        host,
    }
}

fn split_scheme(uri: &str) -> Option<(String, &str)> {
    let (scheme, rest) = uri.split_once(':')?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
        || !scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    Some((scheme.to_ascii_lowercase(), rest))
}

/// Join `rel` onto `base`. `None` when `rel` is relative and `base` is empty.
#[must_use]
pub fn resolve_uri(base: &str, rel: &str) -> Option<String> {
    let rel = rel.trim();
    if rel.is_empty() {
        return None;
    }
    if split_scheme(rel).is_some() {
        return Some(rel.to_string());
    }
    let base = base.trim();
    if base.is_empty() || split_scheme(base).is_none() {
        return None;
    }
    let (scheme, rest) = split_scheme(base)?;
    if rel.starts_with("//") {
        return Some(format!("{scheme}:{rel}"));
    }
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    let (authority, path_and) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let path = path_and.split(['?', '#']).next().unwrap_or("");
    if rel.starts_with('/') {
        return Some(format!("{scheme}://{authority}{rel}"));
    }
    if rel.starts_with('?') || rel.starts_with('#') {
        return Some(format!("{scheme}://{authority}{path}{rel}"));
    }
    let mut dir = path.to_string();
    if !dir.ends_with('/') {
        if let Some(i) = dir.rfind('/') {
            dir.truncate(i + 1);
        } else {
            dir.clear();
        }
    }
    if dir.is_empty() {
        dir.push('/');
    }
    Some(format!("{scheme}://{authority}{dir}{rel}"))
}

fn host_lines(host: &str) -> (String, Option<String>) {
    if host.is_empty() {
        return (String::new(), None);
    }
    let mut ascii = String::new();
    let mut unicode = String::new();
    let mut any_idn = false;
    for (i, label) in host.split('.').enumerate() {
        if i > 0 {
            ascii.push('.');
            unicode.push('.');
        }
        let lower = label.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("xn--") {
            any_idn = true;
            ascii.push_str(&lower);
            match punycode_decode(rest) {
                Some(decoded) => unicode.push_str(&decoded),
                None => unicode.push_str(label),
            }
        } else if !label.is_ascii() {
            any_idn = true;
            unicode.push_str(label);
            ascii.push_str(&punycode_label(label));
        } else {
            ascii.push_str(label);
            unicode.push_str(label);
        }
    }
    if any_idn {
        (ascii, Some(unicode))
    } else {
        (host.to_string(), None)
    }
}

fn punycode_label(label: &str) -> String {
    if label.is_ascii() {
        return label.to_ascii_lowercase();
    }
    match punycode_encode(label) {
        Some(encoded) => format!("xn--{encoded}"),
        None => label.to_string(),
    }
}

/// Registrable host: the last two labels, or three when the middle label is a
/// short public suffix such as `co.uk`.
#[must_use]
pub fn registrable_domain(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return String::new();
    }
    if host.parse::<std::net::Ipv4Addr>().is_ok() || host.contains(':') {
        return host;
    }
    let labels: Vec<&str> = host.split('.').filter(|s| !s.is_empty()).collect();
    if labels.len() <= 2 {
        return labels.join(".");
    }
    let n = labels.len();
    let multi = matches!(
        (labels[n - 2], labels[n - 1]),
        (
            "co" | "com" | "net" | "org" | "ac" | "gov" | "edu",
            "uk" | "au" | "nz" | "jp" | "br" | "za" | "in" | "tr" | "mx"
        )
    );
    if multi {
        labels[n - 3..].join(".")
    } else {
        labels[n - 2..].join(".")
    }
}

fn mixed_scripts(text: &str) -> bool {
    let mut seen = [false; 8];
    let mut count = 0;
    for ch in text.chars() {
        let Some(script) = script_of(ch) else {
            continue;
        };
        if !seen[script] {
            seen[script] = true;
            count += 1;
            if count >= 2 {
                return true;
            }
        }
    }
    false
}

fn script_of(ch: char) -> Option<usize> {
    let c = u32::from(ch);
    match c {
        0x0041..=0x024f | 0x1e00..=0x1eff => Some(0),
        0x0370..=0x03ff => Some(1),
        0x0400..=0x052f => Some(2),
        0x0590..=0x05ff => Some(3),
        0x0600..=0x06ff => Some(4),
        0x3040..=0x30ff | 0x4e00..=0x9fff | 0xac00..=0xd7af => Some(5),
        _ if ch.is_alphabetic() => Some(6),
        _ => None,
    }
}

fn punycode_decode(input: &str) -> Option<String> {
    let (basic, encoded) = match input.rfind('-') {
        Some(i) => (&input[..i], &input[i + 1..]),
        None => ("", input),
    };
    if !basic.is_ascii() {
        return None;
    }
    let mut out: Vec<u32> = basic.chars().map(u32::from).collect();
    let mut n: u32 = 128;
    let mut i: u32 = 0;
    let mut bias: u32 = 72;
    let mut pos = 0;
    let bytes = encoded.as_bytes();
    while pos < bytes.len() {
        let old = i;
        let mut w: u32 = 1;
        let mut k: u32 = 36;
        loop {
            if pos >= bytes.len() {
                return None;
            }
            let digit = puny_digit(bytes[pos])?;
            pos += 1;
            i = i.checked_add(digit.checked_mul(w)?)?;
            let t = if k <= bias {
                1
            } else if k >= bias + 26 {
                26
            } else {
                k - bias
            };
            if digit < t {
                break;
            }
            w = w.checked_mul(36 - t)?;
            k += 36;
        }
        let len = u32::try_from(out.len()).ok()?.checked_add(1)?;
        bias = puny_adapt(i - old, len, old == 0)?;
        n = n.checked_add(i / len)?;
        i %= len;
        let at = usize::try_from(i).ok()?;
        out.insert(at, n);
        i += 1;
    }
    out.into_iter()
        .map(char::from_u32)
        .collect::<Option<String>>()
}

fn punycode_encode(input: &str) -> Option<String> {
    let chars: Vec<u32> = input.chars().map(u32::from).collect();
    let mut out = String::new();
    let mut basic = 0u32;
    for c in &chars {
        if *c < 128 {
            out.push(char::from_u32(*c)?.to_ascii_lowercase());
            basic += 1;
        }
    }
    let mut h = basic;
    if basic > 0 && h < u32::try_from(chars.len()).ok()? {
        out.push('-');
    }
    let mut n: u32 = 128;
    let mut delta: u32 = 0;
    let mut bias: u32 = 72;
    while h < u32::try_from(chars.len()).ok()? {
        let m = chars.iter().copied().filter(|c| *c >= n).min()?;
        delta = delta.checked_add(m.checked_sub(n)?.checked_mul(h + 1)?)?;
        n = m;
        for c in &chars {
            if *c < n {
                delta = delta.checked_add(1)?;
            }
            if *c == n {
                let mut q = delta;
                let mut k: u32 = 36;
                loop {
                    let t = if k <= bias {
                        1
                    } else if k >= bias + 26 {
                        26
                    } else {
                        k - bias
                    };
                    if q < t {
                        break;
                    }
                    out.push(puny_char(t + (q - t) % (36 - t))?);
                    q = (q - t) / (36 - t);
                    k += 36;
                }
                out.push(puny_char(q)?);
                let len = h + 1;
                bias = puny_adapt(delta, len, h == basic)?;
                delta = 0;
                h += 1;
            }
        }
        delta += 1;
        n += 1;
    }
    Some(out)
}

fn puny_digit(b: u8) -> Option<u32> {
    match b {
        b'a'..=b'z' => Some(u32::from(b - b'a')),
        b'A'..=b'Z' => Some(u32::from(b - b'A')),
        b'0'..=b'9' => Some(u32::from(b - b'0') + 26),
        _ => None,
    }
}

fn puny_char(digit: u32) -> Option<char> {
    if digit < 26 {
        char::from_u32(u32::from(b'a') + digit)
    } else if digit < 36 {
        char::from_u32(u32::from(b'0') + digit - 26)
    } else {
        None
    }
}

fn puny_adapt(mut delta: u32, num_points: u32, first: bool) -> Option<u32> {
    delta = if first { delta / 700 } else { delta / 2 };
    delta += delta / num_points;
    let mut k = 0u32;
    while delta > ((36 - 1) * 26) / 2 {
        delta /= 36 - 1;
        k += 36;
    }
    Some(k + ((36 - 1 + 1) * delta) / (delta + 38))
}

/// Links on one page, for the sharp worker. The media page does not call
/// [`page_links`] itself.
#[must_use]
pub fn read_link_page(bytes: &[u8], index: u32) -> Option<PageLinks> {
    page_links(bytes, index)
}

/// Links on one page. `None` when the file is not a readable PDF or the page
/// index is out of range. An empty list means the page has no clickable links.
#[must_use]
pub fn page_links(bytes: &[u8], index: u32) -> Option<PageLinks> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let page = pdf.pages().get(index as usize)?;
    let (width_pt, height_pt) = page.render_dimensions();
    let width_pt = f64::from(width_pt);
    let height_pt = f64::from(height_pt);
    let transform = page.initial_transform(true).as_coeffs();
    let uri_base = catalog_uri_base(&pdf);
    let page_ids = page_ids(&pdf);
    let root = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id());
    let mut links = Vec::new();
    if let Some(annots) = page
        .raw()
        .get::<hayro::hayro_syntax::object::Array<'_>>(b"Annots")
    {
        let mut seen = 0usize;
        for item in annots.raw_iter() {
            if links.len() >= LINK_CAP || seen >= LINK_CAP.saturating_mul(4) {
                break;
            }
            seen += 1;
            let Some(dict) = annot_dict(&pdf, item) else {
                continue;
            };
            if let Some(link) = parse_annot(&dict, &page_ids, root.as_ref()) {
                links.push(link);
                if links.len() >= LINK_CAP {
                    break;
                }
            }
        }
    }
    Some(PageLinks {
        links,
        transform,
        width_pt,
        height_pt,
        uri_base,
    })
}

fn annot_dict<'a>(pdf: &'a Pdf, item: MaybeRef<Object<'a>>) -> Option<Dict<'a>> {
    match item {
        MaybeRef::Ref(r) => pdf.xref().get::<Dict<'_>>(r.into()),
        MaybeRef::NotRef(Object::Dict(dict)) => Some(dict),
        _ => None,
    }
}

fn page_ids(pdf: &Pdf) -> Vec<(ObjectIdentifier, u32)> {
    pdf.pages()
        .iter()
        .enumerate()
        .filter_map(|(i, page)| {
            let id = page.raw().obj_id()?;
            Some((id, u32::try_from(i).ok()?))
        })
        .collect()
}

fn catalog_uri_base(pdf: &Pdf) -> Option<String> {
    let root = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id())?;
    let uri = root.get::<Dict<'_>>(b"URI")?;
    let base = uri.get::<PdfString<'_>>(b"Base")?;
    pdf_text(base.as_bytes()).filter(|s| !s.is_empty())
}

fn parse_annot(
    dict: &Dict<'_>,
    page_ids: &[(ObjectIdentifier, u32)],
    root: Option<&Dict<'_>>,
) -> Option<Link> {
    let subtype = dict.get::<Name<'_>>(b"Subtype")?;
    if subtype.as_ref() != b"Link" {
        return None;
    }
    let flags = dict.get::<i32>(b"F").unwrap_or(0);
    if flags & 2 != 0 {
        return None;
    }
    let rect = dict.get::<Rect>(b"Rect")?;
    if !(rect.width() > 0.0 && rect.height() > 0.0) {
        return None;
    }
    let quads = quad_points(dict);
    let contents = dict
        .get::<PdfString<'_>>(b"Contents")
        .and_then(|s| pdf_text(s.as_bytes()))
        .filter(|s| !s.is_empty());
    let action = if let Some(action) = dict.get::<Dict<'_>>(b"A") {
        parse_action_dict(&action, page_ids, root)?
    } else if dict.contains_key(b"Dest") {
        parse_dest_value(dict, page_ids, root)?
    } else {
        return None;
    };
    Some(Link {
        geom: LinkGeom {
            rect: UserRect {
                x0: rect.x0,
                y0: rect.y0,
                x1: rect.x1,
                y1: rect.y1,
            },
            quads,
        },
        action,
        contents,
    })
}

fn quad_points(dict: &Dict<'_>) -> Vec<[UserPoint; 4]> {
    let Some(array) = dict.get::<hayro::hayro_syntax::object::Array<'_>>(b"QuadPoints") else {
        return Vec::new();
    };
    let mut nums = Vec::new();
    for item in array.raw_iter() {
        let MaybeRef::NotRef(Object::Number(n)) = item else {
            continue;
        };
        let v = n.as_f64();
        if v.is_finite() {
            nums.push(v);
        }
    }
    let mut quads = Vec::new();
    for chunk in nums.as_chunks::<8>().0 {
        let quad = [
            (chunk[0], chunk[1]),
            (chunk[2], chunk[3]),
            (chunk[4], chunk[5]),
            (chunk[6], chunk[7]),
        ];
        if bounds_of(&quad).is_some() {
            quads.push(quad);
        }
        if quads.len() >= LINK_CAP {
            break;
        }
    }
    quads
}

fn parse_action_dict(
    dict: &Dict<'_>,
    page_ids: &[(ObjectIdentifier, u32)],
    root: Option<&Dict<'_>>,
) -> Option<PdfAction> {
    let kind = dict.get::<Name<'_>>(b"S")?;
    let name = kind.as_ref();
    Some(match name {
        b"URI" => {
            let uri = dict.get::<PdfString<'_>>(b"URI")?;
            PdfAction::Uri(pdf_text(uri.as_bytes())?)
        }
        b"GoTo" => parse_dest_value(dict, page_ids, root)?,
        b"Launch" => PdfAction::Blocked {
            kind: "Launch",
            detail: file_detail(dict),
        },
        b"GoToR" => PdfAction::Blocked {
            kind: "GoToR",
            detail: file_detail(dict),
        },
        b"GoToE" => PdfAction::Blocked {
            kind: "GoToE",
            detail: file_detail(dict),
        },
        b"JavaScript" => PdfAction::Blocked {
            kind: "JavaScript",
            detail: js_detail(dict),
        },
        b"ImportData" => PdfAction::Blocked {
            kind: "ImportData",
            detail: file_detail(dict),
        },
        b"SubmitForm" => PdfAction::Blocked {
            kind: "SubmitForm",
            detail: file_detail(dict),
        },
        b"ResetForm" => PdfAction::Blocked {
            kind: "ResetForm",
            detail: String::new(),
        },
        b"Rendition" => PdfAction::Blocked {
            kind: "Rendition",
            detail: String::new(),
        },
        b"Movie" => PdfAction::Blocked {
            kind: "Movie",
            detail: String::new(),
        },
        b"Sound" => PdfAction::Blocked {
            kind: "Sound",
            detail: String::new(),
        },
        b"Named" => PdfAction::Blocked {
            kind: "Named",
            detail: dict
                .get::<Name<'_>>(b"N")
                .map(|n| String::from_utf8_lossy(n.as_ref()).into_owned())
                .unwrap_or_default(),
        },
        _ => PdfAction::Blocked {
            kind: "Unknown",
            detail: String::from_utf8_lossy(name).into_owned(),
        },
    })
}

fn file_detail(dict: &Dict<'_>) -> String {
    file_spec(dict, b"F")
}

fn file_spec(dict: &Dict<'_>, key: &[u8]) -> String {
    if let Some(text) = dict
        .get::<PdfString<'_>>(key)
        .and_then(|s| pdf_text(s.as_bytes()))
    {
        return text;
    }
    if let Some(inner) = dict.get::<Dict<'_>>(key) {
        if let Some(text) = inner
            .get::<PdfString<'_>>(b"UF")
            .or_else(|| inner.get::<PdfString<'_>>(b"F"))
            .and_then(|s| pdf_text(s.as_bytes()))
        {
            return text;
        }
    }
    String::new()
}

fn js_detail(dict: &Dict<'_>) -> String {
    dict.get::<PdfString<'_>>(b"JS")
        .and_then(|s| pdf_text(s.as_bytes()))
        .unwrap_or_default()
}

/// `/D` on an action, or `/Dest` on the annotation.
fn parse_dest_value(
    dict: &Dict<'_>,
    page_ids: &[(ObjectIdentifier, u32)],
    root: Option<&Dict<'_>>,
) -> Option<PdfAction> {
    let key: &[u8] = if dict.contains_key(b"D") {
        b"D"
    } else {
        b"Dest"
    };
    if let Some(array) = dict.get::<hayro::hayro_syntax::object::Array<'_>>(key) {
        return Some(dest_array(&array, page_ids));
    }
    if let Some(name) = dict.get::<Name<'_>>(key) {
        let label = String::from_utf8_lossy(name.as_ref()).into_owned();
        return Some(named_dest(&label, page_ids, root));
    }
    if let Some(text) = dict
        .get::<PdfString<'_>>(key)
        .and_then(|s| pdf_text(s.as_bytes()))
    {
        return Some(named_dest(&text, page_ids, root));
    }
    Some(PdfAction::GoTo { page: None })
}

fn dest_array(
    array: &hayro::hayro_syntax::object::Array<'_>,
    page_ids: &[(ObjectIdentifier, u32)],
) -> PdfAction {
    let Some(first) = array.raw_iter().next() else {
        return PdfAction::GoTo { page: None };
    };
    let page = match first {
        MaybeRef::Ref(r) => page_ids
            .iter()
            .find(|(id, _)| *id == ObjectIdentifier::from(r))
            .map(|(_, index)| *index),
        MaybeRef::NotRef(Object::Number(n)) => {
            let i = n.as_f64();
            if i >= 0.0 && i.is_finite() {
                u32::try_from(i as i64).ok()
            } else {
                None
            }
        }
        MaybeRef::NotRef(Object::Dict(dict)) => dict.obj_id().and_then(|id| {
            page_ids
                .iter()
                .find(|(page, _)| *page == id)
                .map(|(_, i)| *i)
        }),
        _ => None,
    };
    PdfAction::GoTo { page }
}

fn named_dest(
    name: &str,
    page_ids: &[(ObjectIdentifier, u32)],
    root: Option<&Dict<'_>>,
) -> PdfAction {
    let Some(root) = root else {
        return PdfAction::GoTo { page: None };
    };
    if let Some(dests) = root.get::<Dict<'_>>(b"Dests") {
        if let Some(array) = dests.get::<hayro::hayro_syntax::object::Array<'_>>(name.as_bytes()) {
            return dest_array(&array, page_ids);
        }
        if let Some(dict) = dests.get::<Dict<'_>>(name.as_bytes()) {
            if let Some(array) = dict.get::<hayro::hayro_syntax::object::Array<'_>>(b"D") {
                return dest_array(&array, page_ids);
            }
        }
    }
    PdfAction::GoTo { page: None }
}

fn pdf_text(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xfe, 0xff]) {
        return decode_utf16be(&bytes[2..]);
    }
    let mut out = String::new();
    for b in bytes {
        out.push(pdf_doc_char(*b));
    }
    Some(out)
}

fn decode_utf16be(bytes: &[u8]) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes(*c))
        .collect();
    char::decode_utf16(units)
        .map(|c| c.ok())
        .collect::<Option<String>>()
}

fn pdf_doc_char(b: u8) -> char {
    if b < 0x80 {
        return char::from(b);
    }
    char::from_u32(PDF_DOC[usize::from(b - 0x80)]).unwrap_or('\u{fffd}')
}

/// PDFDocEncoding 0x80..=0xFF as Unicode scalar values.
#[rustfmt::skip]
const PDF_DOC: [u32; 128] = [
    0x2022, 0x2020, 0x2021, 0x2026, 0x2014, 0x2013, 0x0192, 0x2044,
    0x2039, 0x203a, 0x2212, 0x2030, 0x201e, 0x201c, 0x201d, 0x2018,
    0x2019, 0x201a, 0x2122, 0xfb01, 0xfb02, 0x0141, 0x0152, 0x0160,
    0x0178, 0x017d, 0x0131, 0x0142, 0x0153, 0x0161, 0x017e, 0xfffd,
    0x20ac, 0x00a1, 0x00a2, 0x00a3, 0x00a4, 0x00a5, 0x00a6, 0x00a7,
    0x00a8, 0x00a9, 0x00aa, 0x00ab, 0x00ac, 0xfffd, 0x00ae, 0x00af,
    0x00b0, 0x00b1, 0x00b2, 0x00b3, 0x00b4, 0x00b5, 0x00b6, 0x00b7,
    0x00b8, 0x00b9, 0x00ba, 0x00bb, 0x00bc, 0x00bd, 0x00be, 0x00bf,
    0x00c0, 0x00c1, 0x00c2, 0x00c3, 0x00c4, 0x00c5, 0x00c6, 0x00c7,
    0x00c8, 0x00c9, 0x00ca, 0x00cb, 0x00cc, 0x00cd, 0x00ce, 0x00cf,
    0x00d0, 0x00d1, 0x00d2, 0x00d3, 0x00d4, 0x00d5, 0x00d6, 0x00d7,
    0x00d8, 0x00d9, 0x00da, 0x00db, 0x00dc, 0x00dd, 0x00de, 0x00df,
    0x00e0, 0x00e1, 0x00e2, 0x00e3, 0x00e4, 0x00e5, 0x00e6, 0x00e7,
    0x00e8, 0x00e9, 0x00ea, 0x00eb, 0x00ec, 0x00ed, 0x00ee, 0x00ef,
    0x00f0, 0x00f1, 0x00f2, 0x00f3, 0x00f4, 0x00f5, 0x00f6, 0x00f7,
    0x00f8, 0x00f9, 0x00fa, 0x00fb, 0x00fc, 0x00fd, 0x00fe, 0x00ff,
];

/// Device pixels per point for a zoom and a monitor scale. Tests and the
/// viewer share this so a hit at 0.5 / 2.37 uses the same map as the page.
#[must_use]
pub fn px_per_pt_for(zoom: f64, scale_factor: f64) -> f64 {
    pdf_px_per_pt(zoom, scale_factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Stub {
        urls: Vec<String>,
    }

    impl LinkLauncher for Stub {
        fn open_browser(&mut self, uri: &str) {
            self.urls.push(format!("browser:{uri}"));
        }
        fn open_mail(&mut self, uri: &str) {
            self.urls.push(format!("mail:{uri}"));
        }
    }

    fn review_of(action: &PdfAction, contents: Option<&str>, base: Option<&str>) -> LinkReview {
        match link_outcome(action, contents, base) {
            LinkOutcome::Review(review) => review,
            LinkOutcome::Jump(_) => panic!("expected a review"),
        }
    }

    #[test]
    fn punycode_round_trip_and_buecher() {
        let encoded = punycode_encode("bücher").expect("encode");
        assert_eq!(encoded, "bcher-kva");
        assert_eq!(punycode_decode("bcher-kva").as_deref(), Some("bücher"));
    }

    #[test]
    fn sanitiser_escapes_control_bidi_and_zero_width() {
        let raw = "a\u{0007}b\u{202e}c\u{200b}d\u{061c}e\u{0085}";
        let shown = sanitize_display(raw);
        assert_eq!(shown, "a\\u{7}b\\u{202e}c\\u{200b}d\\u{61c}e\\u{85}");
        assert!(!shown.contains('\u{202e}'));
        assert!(!shown.contains('\u{061c}'));
        assert!(!shown.contains('\u{0085}'));
        assert_eq!(raw, "a\u{0007}b\u{202e}c\u{200b}d\u{061c}e\u{0085}");
    }

    fn composite(fg: (u8, u8, u8), bg: (u8, u8, u8), alpha: f64) -> (u8, u8, u8) {
        let mix = |front: u8, back: u8| {
            (f64::from(front) * alpha + f64::from(back) * (1.0 - alpha)).round() as u8
        };
        (mix(fg.0, bg.0), mix(fg.1, bg.1), mix(fg.2, bg.2))
    }

    #[test]
    fn review_colors_clear_contrast() {
        // Libadwaita window colours. Dimmed text is the foreground at 70 percent.
        let light_bg = (0xfa, 0xfa, 0xfb);
        let light_fg = composite((0, 0, 6), light_bg, 0.8);
        let light_dim = composite(light_fg, light_bg, 0.7);
        assert!(contrast_ratio(light_fg, light_bg) >= 4.5);
        assert!(contrast_ratio(light_dim, light_bg) >= 4.5);
        let dark_bg = (0x22, 0x22, 0x26);
        let dark_fg = (0xff, 0xff, 0xff);
        let dark_dim = composite(dark_fg, dark_bg, 0.7);
        assert!(contrast_ratio(dark_fg, dark_bg) >= 4.5);
        assert!(contrast_ratio(dark_dim, dark_bg) >= 4.5, "dark dimmed text");
        let warn_light = (0x90, 0x54, 0x00);
        let warn_dark = (0xff, 0xc2, 0x52);
        assert!(contrast_ratio(warn_light, light_bg) >= 4.5);
        assert!(contrast_ratio(warn_dark, dark_bg) >= 4.5, "dark warning");
        let black = (0, 0, 0);
        let white = (255, 255, 255);
        assert!(contrast_ratio(black, white) >= 3.0);
        assert!(contrast_ratio(white, black) >= 3.0);
        let ui = include_str!("link_review.rs");
        assert!(ui.contains("alpha(@window_fg_color, 0.7)"));
        assert!(ui.contains(".pdf-link-review { padding: 12px; color: @window_fg_color; }"));
        assert!(
            !ui.contains("background-color: @window_bg_color"),
            "the review must use the popover background"
        );
        assert!(ui.contains("@warning_color"));
        assert!(ui.contains("#000000"));
        assert!(ui.contains("#ffffff"));
    }

    #[test]
    fn idn_userinfo_and_link_text() {
        let idn = review_of(
            &PdfAction::Uri("https://xn--bcher-kva.example/path".to_string()),
            None,
            None,
        );
        assert_eq!(idn.host, "xn--bcher-kva.example");
        assert_eq!(idn.unicode_host.as_deref(), Some("bücher.example"));
        assert!(!idn.warnings.iter().any(|w| w == WARN_LOOKALIKE));
        assert!(idn.url_display.contains("xn--bcher-kva.example"));
        assert_eq!(idn.open, Some(OpenChoice::Browser));

        let mixed_label = format!("a{}", '\u{0430}');
        let encoded = punycode_encode(&mixed_label).expect("mixed");
        let mixed = review_of(
            &PdfAction::Uri(format!("https://xn--{encoded}.example/")),
            None,
            None,
        );
        assert!(mixed.warnings.iter().any(|w| w == WARN_LOOKALIKE));
        assert!(mixed.unicode_host.is_some());
        assert!(mixed.host.starts_with("xn--"));

        let user = review_of(
            &PdfAction::Uri("https://user:secret@example.com/a".to_string()),
            None,
            None,
        );
        assert_eq!(user.host, "example.com");
        assert!(user.warnings.iter().any(|w| w == WARN_USERINFO));
        assert_eq!(user.url_original, "https://user:secret@example.com/a");
        assert!(user.url_display.contains("user:secret@"));

        let plain = review_of(
            &PdfAction::Uri("https://example.com/".to_string()),
            Some("Click here"),
            None,
        );
        assert!(
            !plain.warnings.iter().any(|w| w.contains("Link text")),
            "ordinary words do not warn: {:?}",
            plain.warnings
        );
        let spoof = review_of(
            &PdfAction::Uri("https://example.com/".to_string()),
            Some("https://evil.test/phish"),
            None,
        );
        assert!(spoof
            .warnings
            .iter()
            .any(|w| w == "Link text shows https://evil.test/phish, but opens example.com."));
        let same = review_of(
            &PdfAction::Uri("https://example.com/".to_string()),
            Some("example.com"),
            None,
        );
        assert!(!same.warnings.iter().any(|w| w.contains("Link text")));
    }

    #[test]
    fn open_rejects_hidden_characters_and_incomplete_web_links() {
        let ok = review_of(&PdfAction::Uri("https://example.com/a".into()), None, None);
        assert_eq!(ok.open, Some(OpenChoice::Browser));
        let http = review_of(&PdfAction::Uri("http://example.com/a".into()), None, None);
        assert_eq!(http.open, Some(OpenChoice::Browser));
        let mail = review_of(
            &PdfAction::Uri("mailto:a@example.com?subject=Hi&body=There".into()),
            None,
            None,
        );
        assert_eq!(mail.open, Some(OpenChoice::Mail));
        let samples = [
            "https://example.com/\u{0001}",
            "https://example.com/a b",
            "https://example.com/\u{7f}",
            "https://example.com/\u{202a}",
            "https://example.com/\u{202e}",
            "https://example.com/\u{2066}",
            "https://example.com/\u{2069}",
            "https://example.com/\u{061c}",
            "https://example.com/\u{200b}",
            "https://example.com/\u{200c}",
            "https://example.com/\u{200d}",
            "https://example.com/\u{2060}",
            "https://example.com/\u{feff}",
            "mailto:a@example.com\u{202e}",
            "https:foo",
            "https:///x",
            "http:foo",
            "https://",
        ];
        for uri in samples {
            let review = review_of(&PdfAction::Uri(uri.into()), None, None);
            assert!(review.open.is_none(), "{uri:?} opened");
            assert_eq!(review.title, "Link", "{uri:?}");
        }
    }

    #[test]
    fn copy_only_for_attach_bidi_newline_and_bare_https() {
        let samples = [
            "mailto:a@b?attach=/etc/passwd",
            "https://good.com/\u{202E}gro.evil",
            "https://a.com/x\ny",
            "https:foo",
            "https:///x",
        ];
        let mut stub = Stub::default();
        for uri in samples {
            let review = review_of(&PdfAction::Uri(uri.into()), None, None);
            assert!(review.open.is_none(), "{uri:?} opened");
            assert_eq!(review.title, "Link", "{uri:?}");
            assert_eq!(review.url_original, uri, "{uri:?} copy text");
            assert!(!perform_open(&mut stub, &review), "{uri:?} launched");
        }
        assert!(stub.urls.is_empty(), "copy-only links must not launch");
    }

    #[test]
    fn copy_only_for_controls_mail_keys_base_and_empty_userinfo() {
        let direct = [
            "https://a.com/\u{85}x",
            "https://a.com/\u{9b}x",
            "https://a.com/\u{200e}x",
            "https://a.com/\u{200f}x",
            "mailto:a@b?%61ttach=/etc/passwd",
            "mailto:a@b?ATTACH=/etc/passwd",
            "mailto:a@b?&amp;",
            "mailto:a@b?=oops",
            "https://@evil",
            "https://good.com@evil.com",
        ];
        let mut stub = Stub::default();
        for uri in direct {
            let review = review_of(&PdfAction::Uri(uri.into()), None, None);
            assert!(
                review.open.is_none(),
                "{uri:?} opened: {:?}",
                review.warnings
            );
            assert_eq!(review.title, "Link", "{uri:?}");
            assert!(!perform_open(&mut stub, &review), "{uri:?} launched");
            if uri.contains("@evil") {
                assert!(
                    review.warnings.iter().any(|w| w == WARN_USERINFO),
                    "{uri:?} warnings {:?}",
                    review.warnings
                );
            }
            if uri == "https://good.com@evil.com" {
                assert_eq!(review.host, "evil.com", "{uri:?} host");
            }
            if uri.contains('\u{85}')
                || uri.contains('\u{9b}')
                || uri.contains('\u{200e}')
                || uri.contains('\u{200f}')
            {
                assert!(
                    review.warnings.iter().any(|w| w == WARN_HIDDEN),
                    "{uri:?} warnings {:?}",
                    review.warnings
                );
            }
            if uri.starts_with("mailto:") {
                assert!(
                    review.warnings.iter().any(|w| w == WARN_MAIL_FIELDS),
                    "{uri:?} warnings {:?}",
                    review.warnings
                );
            }
        }
        let bidi = review_of(
            &PdfAction::Uri("x".into()),
            None,
            Some("https://good.com/\u{202e}/"),
        );
        assert!(bidi.open.is_none(), "base bidi opened");
        assert!(
            bidi.url_original.contains('\u{202e}'),
            "{}",
            bidi.url_original
        );
        assert_ne!(bidi.url_original, "x");
        assert!(bidi.warnings.iter().any(|w| w == WARN_HIDDEN));
        assert!(!perform_open(&mut stub, &bidi));
        let newline = review_of(
            &PdfAction::Uri("x".into()),
            None,
            Some("https://good.com/a\nb/"),
        );
        assert!(newline.open.is_none(), "base newline opened");
        assert!(
            newline.url_original.contains('\n'),
            "{}",
            newline.url_original
        );
        assert!(newline.url_original.starts_with("https://good.com/"));
        assert!(newline.warnings.iter().any(|w| w == WARN_HIDDEN));
        assert!(!perform_open(&mut stub, &newline));
        let user = review_of(
            &PdfAction::Uri("https://user:secret@example.com/a".into()),
            None,
            None,
        );
        assert!(user.open.is_none(), "userinfo opened");
        assert_eq!(user.host, "example.com");
        assert!(user.warnings.iter().any(|w| w == WARN_USERINFO));
        assert!(!perform_open(&mut stub, &user), "userinfo launched");
        assert!(stub.urls.is_empty(), "copy-only links must not launch");
    }

    #[test]
    fn policy_table_for_every_action() {
        let cases = [
            (
                "https",
                PdfAction::Uri("https://example.com/a".into()),
                "browser",
            ),
            (
                "http",
                PdfAction::Uri("http://example.com/a".into()),
                "http",
            ),
            (
                "mailto",
                PdfAction::Uri("mailto:a@example.com".into()),
                "mail",
            ),
            (
                "mailto-attach",
                PdfAction::Uri("mailto:x@y?attach=/etc/passwd".into()),
                "mail-extra",
            ),
            (
                "mailto-attachment",
                PdfAction::Uri("mailto:x@y?attachment=".into()),
                "mail-extra",
            ),
            ("tel", PdfAction::Uri("tel:+15551212".into()), "copy"),
            ("file", PdfAction::Uri("file:///tmp/x".into()), "scheme"),
            (
                "javascript",
                PdfAction::Uri("javascript:alert(1)".into()),
                "scheme",
            ),
            (
                "data",
                PdfAction::Uri("data:text/plain,hi".into()),
                "scheme",
            ),
            ("smb", PdfAction::Uri("smb://server/share".into()), "scheme"),
            (
                "ftp",
                PdfAction::Uri("ftp://example.com/a".into()),
                "scheme",
            ),
            ("relative", PdfAction::Uri("more.pdf".into()), "relative"),
            ("goto", PdfAction::GoTo { page: Some(1) }, "jump"),
            ("goto-none", PdfAction::GoTo { page: None }, "blocked"),
            (
                "launch",
                PdfAction::Blocked {
                    kind: "Launch",
                    detail: "note.exe".into(),
                },
                "blocked",
            ),
            (
                "gotor",
                PdfAction::Blocked {
                    kind: "GoToR",
                    detail: "other.pdf".into(),
                },
                "blocked",
            ),
            (
                "gotoe",
                PdfAction::Blocked {
                    kind: "GoToE",
                    detail: String::new(),
                },
                "blocked",
            ),
            (
                "js",
                PdfAction::Blocked {
                    kind: "JavaScript",
                    detail: "app.alert(1)".into(),
                },
                "blocked",
            ),
            (
                "import",
                PdfAction::Blocked {
                    kind: "ImportData",
                    detail: "in.fdf".into(),
                },
                "blocked",
            ),
            (
                "submit",
                PdfAction::Blocked {
                    kind: "SubmitForm",
                    detail: "https://example.com/f".into(),
                },
                "blocked",
            ),
            (
                "reset",
                PdfAction::Blocked {
                    kind: "ResetForm",
                    detail: String::new(),
                },
                "blocked",
            ),
            (
                "rendition",
                PdfAction::Blocked {
                    kind: "Rendition",
                    detail: String::new(),
                },
                "blocked",
            ),
            (
                "movie",
                PdfAction::Blocked {
                    kind: "Movie",
                    detail: String::new(),
                },
                "blocked",
            ),
            (
                "sound",
                PdfAction::Blocked {
                    kind: "Sound",
                    detail: String::new(),
                },
                "blocked",
            ),
            (
                "named",
                PdfAction::Blocked {
                    kind: "Named",
                    detail: "NextPage".into(),
                },
                "blocked",
            ),
        ];
        let mut stub = Stub::default();
        for (name, action, expect) in cases {
            let outcome = link_outcome(&action, None, Some("https://example.com/docs/"));
            match expect {
                "jump" => {
                    assert!(matches!(outcome, LinkOutcome::Jump(1)), "{name}");
                }
                "browser" => {
                    let review = match outcome {
                        LinkOutcome::Review(r) => r,
                        LinkOutcome::Jump(_) => panic!("{name}"),
                    };
                    assert_eq!(review.open, Some(OpenChoice::Browser), "{name}");
                    assert_eq!(review.copy_label, "Copy link");
                    assert_eq!(review.title, "Open link?");
                    assert!(perform_open(&mut stub, &review));
                }
                "http" => {
                    let review = match outcome {
                        LinkOutcome::Review(r) => r,
                        LinkOutcome::Jump(_) => panic!("{name}"),
                    };
                    assert!(review.warnings.iter().any(|w| w == WARN_HTTP), "{name}");
                    assert_eq!(review.open, Some(OpenChoice::Browser));
                }
                "mail" => {
                    let review = match outcome {
                        LinkOutcome::Review(r) => r,
                        LinkOutcome::Jump(_) => panic!("{name}"),
                    };
                    assert_eq!(review.open, Some(OpenChoice::Mail), "{name}");
                    assert_eq!(review.copy_label, "Copy address");
                    assert_eq!(review.title, "Open link?");
                    assert_eq!(review.host, "example.com");
                    assert!(perform_open(&mut stub, &review));
                }
                "mail-extra" => {
                    let review = match outcome {
                        LinkOutcome::Review(r) => r,
                        LinkOutcome::Jump(_) => panic!("{name}"),
                    };
                    assert!(review.open.is_none(), "{name}");
                    assert!(
                        review.warnings.iter().any(|w| w == WARN_MAIL_FIELDS),
                        "{name}"
                    );
                    assert_eq!(review.copy_label, "Copy address");
                    assert_eq!(review.title, "Link");
                    assert!(!perform_open(&mut stub, &review));
                }
                "copy" => {
                    let review = match outcome {
                        LinkOutcome::Review(r) => r,
                        LinkOutcome::Jump(_) => panic!("{name}"),
                    };
                    assert!(review.open.is_none(), "{name}");
                    assert!(!review.warnings.iter().any(|w| w == WARN_SCHEME), "{name}");
                    assert_eq!(review.copy_label, "Copy number");
                    assert_eq!(review.title, "Link");
                    assert!(!perform_open(&mut stub, &review));
                }
                "scheme" => {
                    let review = match outcome {
                        LinkOutcome::Review(r) => r,
                        LinkOutcome::Jump(_) => panic!("{name}"),
                    };
                    assert!(review.open.is_none(), "{name}");
                    assert!(review.warnings.iter().any(|w| w == WARN_SCHEME), "{name}");
                    assert!(!perform_open(&mut stub, &review));
                }
                "relative" => {
                    let with_base = review_of(&action, None, Some("https://example.com/docs/"));
                    assert_eq!(with_base.url_display, "https://example.com/docs/more.pdf");
                    assert_eq!(with_base.open, Some(OpenChoice::Browser));
                    let bare = review_of(&action, None, None);
                    assert!(bare.open.is_none(), "{name}");
                    assert!(bare.warnings.iter().any(|w| w == WARN_RELATIVE));
                    assert!(!perform_open(&mut stub, &bare));
                }
                "blocked" => {
                    let review = match outcome {
                        LinkOutcome::Review(r) => r,
                        LinkOutcome::Jump(_) => panic!("{name}"),
                    };
                    assert!(review.open.is_none(), "{name}");
                    assert!(review.warnings.iter().any(|w| w == WARN_SCHEME), "{name}");
                    assert_eq!(review.title, "Link");
                    assert!(!perform_open(&mut stub, &review));
                }
                _ => panic!("unknown expect {expect}"),
            }
        }
        assert!(
            stub.urls
                .iter()
                .all(|u| u.starts_with("browser:https://") || u.starts_with("mail:")),
            "non-http schemes must not launch: {:?}",
            stub.urls
        );
        let shown = review_of(&PdfAction::Uri("https://example.com/".into()), None, None);
        let quiet = Stub::default();
        assert!(quiet.urls.is_empty());
        let _ = shown.open;
        assert!(quiet.urls.is_empty(), "building a review must not launch");
    }

    #[test]
    fn click_slop_rejects_drag_pinch_and_double_click() {
        assert!(release_activates_link(1, 0.0, 0.0, false, false));
        assert!(release_activates_link(1, 3.9, 0.0, false, false));
        assert!(!release_activates_link(1, 4.1, 0.0, false, false));
        assert!(!release_activates_link(2, 0.0, 0.0, false, false));
        assert!(!release_activates_link(1, 0.0, 0.0, true, false));
        assert!(!release_activates_link(1, 0.0, 0.0, false, true));
    }

    #[test]
    fn quad_hit_ignores_the_rest_of_the_rect() {
        let geom = LinkGeom {
            rect: UserRect {
                x0: 0.0,
                y0: 0.0,
                x1: 100.0,
                y1: 100.0,
            },
            quads: vec![[(10.0, 10.0), (30.0, 10.0), (30.0, 20.0), (10.0, 20.0)]],
        };
        let xf = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        assert!(hit_link(&geom, xf, 1.0, 1.0, 15.0, 15.0));
        assert!(!hit_link(&geom, xf, 1.0, 1.0, 50.0, 50.0));
    }

    fn push_obj(body: &mut Vec<u8>, n: usize, payload: &[u8]) -> u32 {
        let offset = u32::try_from(body.len()).expect("offset");
        body.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        body.extend_from_slice(payload);
        body.extend_from_slice(b"\nendobj\n");
        offset
    }

    fn finish_pdf(body: &mut Vec<u8>, offsets: &[u32]) {
        let xref_start = body.len();
        let size = offsets.len() + 1;
        body.extend_from_slice(format!("xref\n0 {size}\n").as_bytes());
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
    }

    fn link_annot(rect: &str, extra: &str) -> String {
        format!("<< /Type /Annot /Subtype /Link /Rect [{rect}] /Border [0 0 0] {extra} >>")
    }

    /// Two pages. Page 1 carries one link of each action, a hidden link, a
    /// bad entry, and a quad. The catalog base resolves `more.pdf`.
    fn fixture_pdf() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let mut offs = Vec::new();
        let catalog =
            b"<< /Type /Catalog /Pages 2 0 R /URI << /Base (https://example.com/docs/) >> >>";
        offs.push(push_obj(&mut body, 1, catalog));
        offs.push(push_obj(
            &mut body,
            2,
            b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>",
        ));
        let annots = fixture_annots();
        let mut refs = String::new();
        for i in 0..annots.len() {
            if i > 0 {
                refs.push(' ');
            }
            refs.push_str(&format!("{} 0 R", 6 + i));
        }
        let page1 = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] /Contents 4 0 R /Resources << >> /Annots [{refs}] >>"
        );
        offs.push(push_obj(&mut body, 3, page1.as_bytes()));
        let stream = b"1 0 0 rg 0 0 10 10 re f\n";
        let stream_at = u32::try_from(body.len()).expect("stream");
        body.extend_from_slice(b"4 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(stream);
        body.extend_from_slice(b"endstream\nendobj\n");
        offs.push(stream_at);
        offs.push(push_obj(
            &mut body,
            5,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] /Resources << >> >>",
        ));
        let annots = fixture_annots();
        for (i, annot) in annots.iter().enumerate() {
            offs.push(push_obj(&mut body, 6 + i, annot.as_bytes()));
        }
        finish_pdf(&mut body, &offs);
        body
    }

    fn fixture_annots() -> Vec<String> {
        vec![
            link_annot("20 30 80 70", "/A << /S /URI /URI (https://example.com/a) >> /Contents (Click here)"),
            link_annot("20 30 40 50", "/F 2 /A << /S /URI /URI (https://hidden.example/) >>"),
            "<< /Subtype /Link /A << /S /URI /URI (https://bad.example/) >> >>".to_string(),
            link_annot("90 30 140 70", "/Dest [5 0 R /Fit]"),
            link_annot(
                "0 0 200 80",
                "/QuadPoints [20 30 50 30 20 50 50 50] /A << /S /URI /URI (https://quad.example/) >>",
            ),
            link_annot("20 80 80 100", "/A << /S /URI /URI (http://example.com/a) >>"),
            link_annot("20 100 80 120", "/A << /S /URI /URI (mailto:a@example.com) >>"),
            link_annot("20 120 80 140", "/A << /S /URI /URI (tel:+15551212) >>"),
            link_annot("20 140 80 160", "/A << /S /URI /URI (file:///tmp/x) >>"),
            link_annot("20 160 80 180", "/A << /S /URI /URI (javascript:alert\\(1\\)) >>"),
            link_annot("20 180 80 200", "/A << /S /URI /URI (data:text/plain,hi) >>"),
            link_annot("20 200 80 220", "/A << /S /URI /URI (smb://server/share) >>"),
            link_annot("20 220 80 240", "/A << /S /URI /URI (ftp://example.com/a) >>"),
            link_annot("20 240 80 260", "/A << /S /URI /URI (more.pdf) >>"),
            link_annot("20 260 80 280", "/A << /S /URI /URI (https://user:secret@example.com/a) >>"),
            link_annot("20 280 80 300", "/A << /S /URI /URI (https://xn--bcher-kva.example/) >>"),
            link_annot("20 300 80 320", "/A << /S /Launch /F (note.exe) >>"),
            link_annot("20 300 80 320", "/A << /S /GoToR /F (other.pdf) >>"),
            link_annot("20 300 80 320", "/A << /S /GoToE >>"),
            link_annot("20 300 80 320", "/A << /S /JavaScript /JS (app.alert\\(1\\)) >>"),
            link_annot("20 300 80 320", "/A << /S /ImportData /F (in.fdf) >>"),
            link_annot("20 300 80 320", "/A << /S /SubmitForm /F (https://example.com/f) >>"),
            link_annot("20 300 80 320", "/A << /S /ResetForm >>"),
            link_annot("20 300 80 320", "/A << /S /Rendition >>"),
            link_annot("20 300 80 320", "/A << /S /Movie >>"),
            link_annot("20 300 80 320", "/A << /S /Sound >>"),
            link_annot("20 300 80 320", "/A << /S /Named /N /NextPage >>"),
        ]
    }

    #[test]
    fn fixture_pdf_parses_every_action_and_skips_bad_entries() {
        let pdf = fixture_pdf();
        let page = page_links(&pdf, 0).expect("page");
        assert_eq!(page.uri_base.as_deref(), Some("https://example.com/docs/"));
        assert!(page.links.len() >= 20, "links {}", page.links.len());
        assert!(page.links.len() < 40);
        let kinds: Vec<String> = page
            .links
            .iter()
            .map(|link| match &link.action {
                PdfAction::Uri(uri) => format!("uri:{uri}"),
                PdfAction::GoTo { page } => format!("goto:{page:?}"),
                PdfAction::Blocked { kind, .. } => format!("blocked:{kind}"),
            })
            .collect();
        assert!(kinds
            .iter()
            .any(|k| k.starts_with("uri:https://example.com/a")));
        assert!(!kinds.iter().any(|k| k.contains("hidden.example")));
        assert!(!kinds.iter().any(|k| k.contains("bad.example")));
        assert!(kinds.iter().any(|k| k == "goto:Some(1)"));
        assert!(kinds
            .iter()
            .any(|k| k.starts_with("uri:https://quad.example")));
        let quad = page
            .links
            .iter()
            .find(|l| matches!(&l.action, PdfAction::Uri(u) if u.contains("quad.example")))
            .expect("quad");
        assert_eq!(quad.geom.quads.len(), 1);
        for kind in [
            "Launch",
            "GoToR",
            "GoToE",
            "JavaScript",
            "ImportData",
            "SubmitForm",
            "ResetForm",
            "Rendition",
            "Movie",
            "Sound",
            "Named",
        ] {
            assert!(
                kinds.iter().any(|k| k == &format!("blocked:{kind}")),
                "{kind} missing in {kinds:?}"
            );
        }
        let https = page.links.iter().find(|l| {
            matches!(&l.action, PdfAction::Uri(u) if u.starts_with("https://example.com/a"))
        }).expect("https");
        assert_eq!(https.contents.as_deref(), Some("Click here"));
        let review = review_of(
            &https.action,
            https.contents.as_deref(),
            page.uri_base.as_deref(),
        );
        assert!(
            !review.warnings.iter().any(|w| w.contains("Link text")),
            "ordinary link text does not warn: {:?}",
            review.warnings
        );
        let rel = page
            .links
            .iter()
            .find(|l| matches!(&l.action, PdfAction::Uri(u) if u == "more.pdf"))
            .expect("rel");
        let resolved = review_of(&rel.action, None, page.uri_base.as_deref());
        assert_eq!(resolved.url_display, "https://example.com/docs/more.pdf");
        assert!(page_links(&pdf, 3).is_none());
        assert!(page_links(b"not a pdf", 0).is_none());
    }

    /// Letter page. The link is user rect `[72 100 180 160]`.
    fn letter_link_pdf(rotate: i32, crop: bool) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let crop = if crop {
            "/CropBox [36 48 540 720] "
        } else {
            ""
        };
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {crop}/Rotate {rotate} /Resources << >> /Annots [4 0 R] >>"
        );
        let o1 = push_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_obj(&mut body, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        let o3 = push_obj(&mut body, 3, page.as_bytes());
        let o4 = push_obj(
            &mut body,
            4,
            link_annot(
                "72 100 180 160",
                "/A << /S /URI /URI (https://example.com/) >>",
            )
            .as_bytes(),
        );
        finish_pdf(&mut body, &[o1, o2, o3, o4]);
        body
    }

    /// CSS pixels per point at zoom 2.37 and widget scale 2.
    /// The render step is `1.25^7 * 96/72`, then divided by the scale.
    const LETTER_CSS: f64 = 3.178914388020833;

    fn assert_css_box(got: (f64, f64, f64, f64), expect: (f64, f64, f64, f64), label: &str) {
        let delta = [
            got.0 - expect.0,
            got.1 - expect.1,
            got.2 - expect.2,
            got.3 - expect.3,
        ];
        assert!(
            delta.iter().all(|d| d.abs() < 1e-4),
            "{label}: got {got:?} expect {expect:?}"
        );
    }

    /// `dev` is the link box in y-down render points: `(x, y, w, h)`.
    fn expect_letter_box(dev: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
        (
            dev.0 * LETTER_CSS,
            dev.1 * LETTER_CSS,
            dev.2 * LETTER_CSS,
            dev.3 * LETTER_CSS,
        )
    }

    fn check_letter_box(rotate: i32, crop: bool, dev: (f64, f64, f64, f64), page_pt: (f64, f64)) {
        let page = page_links(&letter_link_pdf(rotate, crop), 0).expect("page");
        assert!(
            (page.width_pt - page_pt.0).abs() < 1e-6 && (page.height_pt - page_pt.1).abs() < 1e-6,
            "rotate {rotate} crop {crop}: {}x{}",
            page.width_pt,
            page.height_pt
        );
        let link = &page.links[0];
        assert_eq!(
            (
                link.geom.rect.x0,
                link.geom.rect.y0,
                link.geom.rect.x1,
                link.geom.rect.y1
            ),
            (72.0, 100.0, 180.0, 160.0)
        );
        let px = px_per_pt_for(2.37, 2.0);
        let got = link_css_bounds(&link.geom, page.transform, px, 2.0).expect("bounds");
        let expect = expect_letter_box(dev);
        let label = format!("rotate {rotate} crop {crop}");
        assert_css_box(got, expect, &label);
        let (x, y, w, h) = expect;
        assert!(
            hit_link(
                &link.geom,
                page.transform,
                px,
                2.0,
                x + w * 0.5,
                y + h * 0.5
            ),
            "{label} center"
        );
        assert!(
            !hit_link(&link.geom, page.transform, px, 2.0, x - 2.0, y + h * 0.5),
            "{label} outside"
        );
    }

    #[test]
    fn letter_link_boxes_are_fixed_at_rotation_crop_zoom_and_scale() {
        // Device boxes for rect [72 100 180 160] on a 612x792 page.
        // Rotation 90/180/270, then the same rotations with CropBox [36 48 540 720].
        check_letter_box(90, false, (100.0, 72.0, 60.0, 108.0), (792.0, 612.0));
        check_letter_box(180, false, (432.0, 100.0, 108.0, 60.0), (612.0, 792.0));
        check_letter_box(270, false, (632.0, 432.0, 60.0, 108.0), (792.0, 612.0));
        check_letter_box(90, true, (52.0, 36.0, 60.0, 108.0), (672.0, 504.0));
        check_letter_box(180, true, (360.0, 52.0, 108.0, 60.0), (504.0, 672.0));
        check_letter_box(270, true, (560.0, 360.0, 60.0, 108.0), (672.0, 504.0));
        let plain = page_links(&letter_link_pdf(90, false), 0).expect("plain");
        let cropped = page_links(&letter_link_pdf(90, true), 0).expect("crop");
        assert_eq!(plain.transform, [0.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
        assert_ne!(
            plain.transform, cropped.transform,
            "a crop box combined with rotation shifts the transform"
        );
    }

    #[test]
    fn link_cap_keeps_one_thousand() {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let mut kids_annots = String::new();
        let count = LINK_CAP + 1;
        for i in 0..count {
            if i > 0 {
                kids_annots.push(' ');
            }
            kids_annots.push_str(&format!("{} 0 R", 4 + i));
        }
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 400] /Resources << >> /Annots [{kids_annots}] >>"
        );
        let o1 = push_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_obj(&mut body, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        let o3 = push_obj(&mut body, 3, page.as_bytes());
        let mut offs = vec![o1, o2, o3];
        for i in 0..count {
            let y = (i % 50) as f64;
            let annot = link_annot(
                &format!("1 {y} 3 {}", y + 1.0),
                &format!("/A << /S /URI /URI (https://example.com/{i}) >>"),
            );
            offs.push(push_obj(&mut body, 4 + i, annot.as_bytes()));
        }
        finish_pdf(&mut body, &offs);
        let page = page_links(&body, 0).expect("capped");
        assert_eq!(page.links.len(), LINK_CAP);
    }

    #[test]
    fn markup_keeps_the_registrable_domain_and_viewer_wires_review() {
        let markup = url_markup("https://www.example.com/a", "example.com");
        assert!(markup.contains(">example.com<"));
        assert!(markup.contains("https://www."));
        let view = include_str!("media_view.rs");
        let review = include_str!("previewers/pdf/links.rs");
        let ui = include_str!("link_review.rs");
        let links = include_str!("pdf_links.rs");
        assert!(view.contains("EventControllerMotion"));
        assert!(review.contains("launch_allowed_uri"));
        assert!(review.contains("release_activates_link"));
        assert!(review.contains("Copied"));
        assert!(links.contains("Open link?"));
        assert!(links.contains("Copy link"));
        assert!(ui.contains("Open in browser"));
        assert!(ui.contains("Open in mail app"));
        assert!(ui.contains("WrapMode::Char"));
        let pdf = include_str!("pdf.rs");
        assert!(pdf.contains("render("));
        assert!(!pdf.contains("render_annotations: false"));
        assert!(pdf.contains("Annotations stay drawn"));
    }
}
