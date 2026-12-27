//! Downloads the 3D models a tscircuit board links by URL (`model_step_url`), once, into a cache.
//!
//! The rules, all of them kept here and tested without a network (the transport is a trait):
//!
//! - `https` only: a URL that is not `https`, or names a user and password, is refused, and so
//!   is a redirect to one;
//! - at most 3 redirects, each followed to an `https` address;
//! - at most 50 MB for one model, and 30 seconds for all of it (every redirect and the reading
//!   included);
//! - no cookies, no credentials, and no request header but a plain client name;
//! - a content-addressed cache in the platform cache folder (`dutchman/models`), the file named
//!   by the SHA-256 of the URL and holding the bytes; a URL is fetched once, then read from the
//!   cache, which is used even when downloads are off;
//! - STEP, OBJ, GLB/glTF, STL and WRL models are accepted. OBJ materials and glTF buffers
//!   use the same download rules; open meshes remain shells with a note. WRL uses the STEP placement frame.
//!
//! Any failure leaves the model unresolved: the part gets its generic body and a note says the
//! model at that host could not be downloaded. Nothing is cached for a failure.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use board_model::{EmbeddedModel, ModelSource, Note, ReadOutcome, Severity};
use sha2::{Digest, Sha256};

/// The most redirects followed for one model.
pub const MAX_REDIRECTS: usize = 3;
/// The most bytes of one model.
pub const MAX_BYTES: usize = 50 << 20;
/// The longest one model may take, from the first request to the last byte.
pub const TIMEOUT: Duration = Duration::from_secs(30);
/// The most the models of one board may add up to; the rest are left to the generic bodies.
pub const MAX_TOTAL_BYTES: usize = board_model::MAX_INPUT_BYTES;
/// The most URLs looked at on one board.
const MAX_URLS: usize = 2_000;
/// The name the client gives itself.
const CLIENT: &str = "Dutchman-Electronics";

/// Why a model could not be had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Not an `https` address (or a redirect to one).
    NotHttps,
    /// The address names a user, which is a credential.
    Credentials,
    TooManyRedirects,
    /// A redirect with no usable address.
    BadRedirect,
    TooBig,
    TimedOut,
    /// The server answered with this status.
    Status(u16),
    /// No connection, or a failed one.
    Network(String),
    /// What came back is not a STEP file.
    NotStep,
    /// Downloads are turned off and the cache has nothing for the address.
    Off,
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Why::NotHttps => write!(f, "the address is not https"),
            Why::Credentials => write!(f, "the address carries a user name"),
            Why::TooManyRedirects => write!(f, "more than {MAX_REDIRECTS} redirects"),
            Why::BadRedirect => write!(f, "a redirect without a usable address"),
            Why::TooBig => write!(f, "larger than {} MB", MAX_BYTES >> 20),
            Why::TimedOut => write!(f, "no answer within {} seconds", TIMEOUT.as_secs()),
            Why::Status(code) => write!(f, "the server answered {code}"),
            Why::Network(why) => write!(f, "{why}"),
            Why::NotStep => write!(f, "what came back is not a STEP file"),
            Why::Off => write!(f, "downloads are turned off and it is not in the cache"),
        }
    }
}

/// The limits of one download; [`Limits::default`] are the owner's rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub redirects: usize,
    pub bytes: usize,
    pub timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            redirects: MAX_REDIRECTS,
            bytes: MAX_BYTES,
            timeout: TIMEOUT,
        }
    }
}

/// One answer: the status, where a redirect points, and the body.
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub body: Box<dyn Read>,
}

/// One request, redirects not followed: [`fetch`] decides what to follow.
pub trait Transport {
    /// Asks for `url` (an `https` address), giving up after `timeout`.
    fn get(&self, url: &str, timeout: Duration) -> Result<Reply, Why>;
}

/// Where an address is: the host between `https://` and the next `/`, `?` or `#`, and whether
/// it names a user.
fn authority(url: &str) -> Option<(&str, bool)> {
    let rest = url
        .get(..8)
        .filter(|s| s.eq_ignore_ascii_case("https://"))?;
    let rest = url.get(rest.len()..)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest.get(..end)?;
    (!host.is_empty()).then_some((host, host.contains('@')))
}

/// The host of an `https` address, for notes (no port, no user).
pub fn host_of(url: &str) -> String {
    let host = authority(url).map_or_else(
        || url.split('/').nth(2).unwrap_or("an unknown host"),
        |(h, _)| h.rsplit('@').next().unwrap_or(h),
    );
    host.split(':').next().unwrap_or(host).to_string()
}

/// The address a `Location` header names, from the address it answered.
fn redirect_target(base: &str, location: &str) -> Option<String> {
    let location = location.trim();
    if location.is_empty() || location.contains(['\r', '\n']) {
        return None;
    }
    if let Some((scheme, _)) = location.split_once("://") {
        return scheme
            .chars()
            .all(|c| c.is_ascii_alphabetic())
            .then(|| location.to_string());
    }
    let (host, _) = authority(base)?;
    if let Some(rest) = location.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    if location.starts_with('/') {
        return Some(format!("https://{host}{location}"));
    }
    // Relative to the folder of the address that answered.
    let path_start = base.get(8..)?.find('/').map(|i| i.saturating_add(8));
    let folder = match path_start {
        Some(start) => {
            let path = base.get(start..)?.split(['?', '#']).next()?;
            path.rsplit_once('/')
                .map_or("/", |(dir, _)| if dir.is_empty() { "" } else { dir })
        }
        None => "",
    };
    Some(format!("https://{host}{folder}/{location}"))
}

/// Downloads `url` through `transport` within `limits`: the redirects followed to `https`
/// addresses, the body read up to the byte limit, all within the time limit.
pub fn fetch(transport: &dyn Transport, url: &str, limits: &Limits) -> Result<Vec<u8>, Why> {
    let started = Instant::now();
    fetch_with_clock(transport, url, limits, &|| started.elapsed())
}

/// Elapsed time is injected so deadline tests never wait for wall time.
fn fetch_with_clock(
    transport: &dyn Transport,
    url: &str,
    limits: &Limits,
    elapsed: &dyn Fn() -> Duration,
) -> Result<Vec<u8>, Why> {
    let mut current = url.to_string();
    for hop in 0..=limits.redirects {
        match authority(&current) {
            None => return Err(Why::NotHttps),
            Some((_, true)) => return Err(Why::Credentials),
            Some(_) => {}
        }
        let remaining = limits
            .timeout
            .checked_sub(elapsed())
            .filter(|d| !d.is_zero())
            .ok_or(Why::TimedOut)?;
        let reply = transport.get(&current, remaining)?;
        match reply.status {
            200..=299 => return read_body(reply.body, limits, elapsed),
            301 | 302 | 303 | 307 | 308 => {
                if hop == limits.redirects {
                    return Err(Why::TooManyRedirects);
                }
                let target = reply
                    .location
                    .as_deref()
                    .and_then(|l| redirect_target(&current, l))
                    .ok_or(Why::BadRedirect)?;
                current = target;
            }
            other => return Err(Why::Status(other)),
        }
    }
    Err(Why::TooManyRedirects)
}

/// Reads a body up to the byte limit and within the time left.
fn read_body(
    mut body: Box<dyn Read>,
    limits: &Limits,
    elapsed: &dyn Fn() -> Duration,
) -> Result<Vec<u8>, Why> {
    let mut bytes = Vec::new();
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        if elapsed() >= limits.timeout {
            return Err(Why::TimedOut);
        }
        let n = match body.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) =>
            {
                return Err(Why::TimedOut)
            }
            Err(e) => return Err(Why::Network(e.to_string())),
        };
        if bytes.len().saturating_add(n) > limits.bytes {
            return Err(Why::TooBig);
        }
        bytes.extend_from_slice(chunk.get(..n).unwrap_or_default());
    }
}

/// The real transport: one `https` request per call with no redirects, cookies or credentials.
pub struct Https {
    agent: ureq::Agent,
}

impl Https {
    pub fn new() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .redirects(0)
                .https_only(true)
                .user_agent(CLIENT)
                .build(),
        }
    }
}

impl Default for Https {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for Https {
    fn get(&self, url: &str, timeout: Duration) -> Result<Reply, Why> {
        let response = match self.agent.get(url).timeout(timeout).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => {
                let text = t.to_string();
                return Err(if text.to_ascii_lowercase().contains("timed out") {
                    Why::TimedOut
                } else {
                    Why::Network(text)
                });
            }
        };
        Ok(Reply {
            status: response.status(),
            location: response.header("Location").map(str::to_string),
            body: Box::new(response.into_reader()),
        })
    }
}

// ---------------------------------------------------------------------------------------------
// The cache
// ---------------------------------------------------------------------------------------------

/// The cache folder under `base`: `dutchman/models`.
fn models_under(base: PathBuf) -> PathBuf {
    base.join("dutchman").join("models")
}

/// The platform cache folder for the models: `$XDG_CACHE_HOME` or `~/.cache` on Linux,
/// `~/Library/Caches` on macOS, `%LOCALAPPDATA%` on Windows, then `dutchman/models`.
pub fn cache_dir() -> Option<PathBuf> {
    cache_dir_in(std::env::consts::OS, &|name| std::env::var_os(name))
}

fn cache_dir_in(os: &str, var: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let set = |name: &str| var(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = match os {
        "windows" => set("LOCALAPPDATA")?,
        "macos" => set("HOME")?.join("Library").join("Caches"),
        _ => match set("XDG_CACHE_HOME").filter(|p| p.is_absolute()) {
            Some(p) => p,
            None => set("HOME")?.join(".cache"),
        },
    };
    Some(models_under(base))
}

/// The cache file name for a URL: the SHA-256 of the URL as lowercase hex.
pub fn cache_key(url: &str) -> String {
    format!("{:x}", Sha256::digest(url.as_bytes()))
}

/// Whether the bytes are a STEP file: they open with `ISO-10303-21`.
fn is_step(bytes: &[u8]) -> bool {
    let head = bytes.get(..bytes.len().min(512)).unwrap_or_default();
    head.trim_ascii_start().starts_with(b"ISO-10303-21")
}

/// What fetches and remembers models.
pub struct Downloader {
    transport: Box<dyn Transport>,
    cache: Option<PathBuf>,
    /// May a request be made at all? The cache is read either way.
    network: bool,
    limits: Limits,
}

impl Downloader {
    /// The real downloader: the platform cache, and the network when `network` is true.
    pub fn system(network: bool) -> Self {
        Self::new(
            Box::new(Https::new()),
            cache_dir(),
            network,
            Limits::default(),
        )
    }

    /// A downloader that asks no one and has no cache: every address is `Why::Off`.
    pub fn off() -> Self {
        struct Nobody;
        impl Transport for Nobody {
            fn get(&self, _: &str, _: Duration) -> Result<Reply, Why> {
                Err(Why::Off)
            }
        }
        Self::new(Box::new(Nobody), None, false, Limits::default())
    }

    pub fn new(
        transport: Box<dyn Transport>,
        cache: Option<PathBuf>,
        network: bool,
        limits: Limits,
    ) -> Self {
        Self {
            transport,
            cache,
            network,
            limits,
        }
    }

    fn cached(&self, url: &str, valid: fn(&[u8]) -> bool) -> Option<Vec<u8>> {
        let path = self.cache.as_ref()?.join(cache_key(url));
        let file = std::fs::File::open(path).ok()?;
        let mut bytes = Vec::new();
        file.take(
            u64::try_from(self.limits.bytes)
                .unwrap_or(u64::MAX)
                .saturating_add(1),
        )
        .read_to_end(&mut bytes)
        .ok()?;
        (bytes.len() <= self.limits.bytes && valid(&bytes)).then_some(bytes)
    }

    /// Keeps the bytes for next time (best effort: a cache that cannot be written is not an
    /// error), written beside the final name first and then renamed.
    fn remember(&self, url: &str, bytes: &[u8]) {
        let Some(dir) = self.cache.as_ref() else {
            return;
        };
        let target = dir.join(cache_key(url));
        let partial = dir.join(format!(".{}.partial", cache_key(url)));
        let written = std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&partial, bytes))
            .and_then(|()| std::fs::rename(&partial, &target));
        if written.is_err() {
            let _ = std::fs::remove_file(&partial);
        }
    }

    /// The STEP model at `url`: from the cache when it is there, else downloaded (when allowed)
    /// and cached.
    pub fn obtain(&self, url: &str) -> Result<Vec<u8>, Why> {
        self.resource(url, is_step)
    }

    fn resource(&self, url: &str, valid: fn(&[u8]) -> bool) -> Result<Vec<u8>, Why> {
        match authority(url) {
            None => return Err(Why::NotHttps),
            Some((_, true)) => return Err(Why::Credentials),
            Some(_) => {}
        }
        if let Some(bytes) = self.cached(url, valid) {
            return Ok(bytes);
        }
        if !self.network {
            return Err(Why::Off);
        }
        let bytes = fetch(self.transport.as_ref(), url, &self.limits)?;
        if !valid(&bytes) {
            return Err(Why::NotStep);
        }
        self.remember(url, &bytes);
        Ok(bytes)
    }

    /// The cache folder, when there is one.
    pub fn cache(&self) -> Option<&Path> {
        self.cache.as_deref()
    }
}

/// Whether the environment turns downloads off: `DUTCHMAN_NO_DOWNLOADS=1`.
pub fn disabled_by_environment() -> bool {
    std::env::var("DUTCHMAN_NO_DOWNLOADS").is_ok_and(|v| v.trim() == "1")
}

// ---------------------------------------------------------------------------------------------
// The board's models
// ---------------------------------------------------------------------------------------------

/// Whether a linked file is a web address.
pub fn is_url(file: &str) -> bool {
    let lower = file.get(..8).unwrap_or(file).to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// What stands before the address of a file that another file beside the board names, once it is
/// taken from that file's folder, so that it is not taken from there twice.
const BESIDE: &str = "beside://";
/// The most links that are not loaded from the board's folder that are named one by one.
const MAX_NAMED: usize = 20;
/// The most characters of a link that a note quotes.
const MAX_QUOTED: usize = 200;

/// Where the linked model files of one pass come from.
#[derive(Clone, Copy)]
enum Links<'a> {
    Web(&'a Downloader),
    /// The folder of the board file, for the links that are relative paths.
    Folder(&'a Path),
}

impl Links<'_> {
    fn takes(self, file: &str) -> bool {
        is_url(file) == matches!(self, Links::Web(_))
    }

    fn fetch(self, address: &str, valid: fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
        match self {
            Links::Web(downloader) => downloader
                .resource(address, valid)
                .map_err(|why| why.to_string()),
            Links::Folder(folder) => {
                let link = address.strip_prefix(BESIDE).unwrap_or(address);
                read_beside(folder, link)
            }
        }
    }

    /// The address of a file that the file at `base` names, such as a material library.
    fn companion(self, base: &str, uri: &str) -> Option<String> {
        match self {
            Links::Web(_) => redirect_target(base, uri),
            Links::Folder(_) if uri.starts_with(BESIDE) => Some(uri.to_string()),
            Links::Folder(_) => {
                // An address that is complete in itself does not start in the file's folder.
                if uri.is_empty() || uri.starts_with(['/', '\\']) || uri.contains(':') {
                    return None;
                }
                let base = base.strip_prefix(BESIDE).unwrap_or(base);
                let end = base.rfind(['/', '\\']).map_or(0, |i| i.saturating_add(1));
                Some(format!("{BESIDE}{}{uri}", base.get(..end)?))
            }
        }
    }

    /// The part of an address whose end says what kind of file it is.
    fn path_of(self, address: &str) -> &str {
        match self {
            Links::Web(_) => address.split(['?', '#']).next().unwrap_or(address),
            Links::Folder(_) => address,
        }
    }

    /// What a note calls the place of a file.
    fn label(self, address: &str) -> String {
        match self {
            Links::Web(_) => host_of(address),
            Links::Folder(_) => quoted(address.strip_prefix(BESIDE).unwrap_or(address)),
        }
    }

    fn name(self, address: &str) -> String {
        match self {
            Links::Web(_) => name_of(address),
            Links::Folder(_) => name_of(&address.replace(['\\', '?', '#', ':'], "/")),
        }
    }
}

/// A link as a note quotes it: bounded, and on one line.
fn quoted(link: &str) -> String {
    let mut short: String = link.chars().take(MAX_QUOTED).collect();
    if short.len() < link.len() {
        short.push_str("...");
    }
    format!("{short:?}")
}

/// Reads the file that a relative link names below `folder`. As a link may be written with percent
/// escapes, it is tried as written first and then decoded; both are held to the same rules.
fn read_beside(folder: &Path, link: &str) -> Result<Vec<u8>, String> {
    use crate::linked::Beside;
    let mut found = crate::linked::beside(folder, link);
    if matches!(found, Beside::Missing) {
        if let Some(decoded) = crate::percent::decoded(link) {
            found = crate::linked::beside(folder, &decoded);
        }
    }
    let path = match found {
        Beside::Found(path) => path,
        Beside::Missing => return Err("there is no such file".into()),
        Beside::Refused => {
            return Err(
                "only a relative path that stays in the board file's folder is followed".into(),
            )
        }
    };
    let mut bytes = Vec::new();
    let limit = u64::try_from(MAX_BYTES).unwrap_or(u64::MAX);
    std::fs::File::open(path)
        .and_then(|file| file.take(limit.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(|_| "the file cannot be read")?;
    if bytes.len() > MAX_BYTES {
        return Err(Why::TooBig.to_string());
    }
    Ok(bytes)
}

/// The file name of a URL's path, for naming the model.
fn name_of(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or_default();
    if last.is_empty() || last.contains(':') {
        "model.step".into()
    } else if last.to_ascii_lowercase().ends_with(".step")
        || last.to_ascii_lowercase().ends_with(".stp")
    {
        last.into()
    } else {
        format!("{last}.step")
    }
}

/// Replaces each model linked by URL with the STEP model downloaded (or cached) for it, and
/// says in notes which could not be had; those stay linked, so their parts get a generic body.
pub fn resolve(outcome: &mut ReadOutcome, downloader: &Downloader) -> Vec<Note> {
    load(outcome, Links::Web(downloader))
}

/// Replaces each model linked by a relative path with the STEP model of the file that lies there,
/// below the folder of the board file `board`, and says in notes which were not loaded and why.
/// The file is hostile input: nothing outside that folder is read, also not through a symbolic
/// link. A mesh is converted, and its material and texture files are read the same way.
pub fn resolve_beside(outcome: &mut ReadOutcome, board: &Path) -> Vec<Note> {
    let folder = board
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    load(outcome, Links::Folder(folder))
}

fn load(outcome: &mut ReadOutcome, links: Links<'_>) -> Vec<Note> {
    let mut urls: BTreeMap<String, usize> = BTreeMap::new();
    for m in outcome
        .board
        .components
        .iter()
        .flat_map(|p| p.models.iter())
        .chain(outcome.board.free_models.iter())
    {
        if let ModelSource::External { file, .. } = &m.source {
            if links.takes(file) {
                *urls.entry(file.clone()).or_default() += 1;
            }
        }
    }
    let mut notes = Vec::new();
    let mut got: BTreeMap<String, String> = BTreeMap::new();
    // (host, why) -> how many models.
    let mut failed: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut total = 0usize;
    // The links that were not loaded from the folder: the link, why, and how many models.
    let mut not_loaded: Vec<(&str, String, usize)> = Vec::new();
    for (n, (url, &uses)) in urls.iter().enumerate() {
        if n >= MAX_URLS {
            let rest = urls.len().saturating_sub(MAX_URLS);
            notes.push(Note {
                severity: Severity::Warning,
                message: format!(
                    "{rest} more linked model(s) were not looked at (limit {MAX_URLS})"
                ),
            });
            break;
        }
        let result = links.fetch(url, |_| true).and_then(|bytes| {
            total = total.saturating_add(bytes.len());
            if total > MAX_TOTAL_BYTES {
                Err(Why::TooBig.to_string())
            } else {
                Ok(bytes)
            }
        });
        match result {
            Ok(bytes) => {
                let step = if is_step(&bytes) {
                    bytes
                } else {
                    let converted = (|| -> Result<_, String> {
                        let path = links.path_of(url).to_ascii_lowercase();
                        let mut obj = if path.ends_with(".wrl")
                            || path.ends_with(".wrz")
                            || bytes.starts_with(b"#VRML")
                        {
                            let (obj, omitted) = crate::wrl::parse(&bytes)?;
                            notes.extend(omitted.into_iter().map(|message| Note {
                                severity: Severity::Dropped,
                                message,
                            }));
                            obj
                        } else if bytes.starts_with(b"glTF")
                            || path.ends_with(".gltf")
                            || bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{')
                        {
                            crate::gltf::parse(&bytes, |uri| {
                                let target =
                                    links.companion(url, uri).ok_or("invalid glTF buffer URL")?;
                                let data = links
                                    .fetch(&target, |_| true)
                                    .map_err(|why| format!("glTF buffer unavailable: {why}"))?;
                                total = total.saturating_add(data.len());
                                if total > MAX_TOTAL_BYTES {
                                    return Err("glTF buffer byte budget exceeded".into());
                                }
                                Ok(data)
                            })?
                        } else if path.ends_with(".stl") {
                            crate::stl::parse(&bytes)?
                        } else {
                            crate::obj::parse(&bytes)?
                        };
                        let mut colors = obj.colors.clone();
                        for library in obj.libraries.clone() {
                            let target = links
                                .companion(url, &library)
                                .ok_or("invalid material URL")?;
                            let material =
                                links.fetch(&target, |b| crate::obj::materials(b).is_ok());
                            match material {
                                Ok(data) => {
                                    total = total.saturating_add(data.len());
                                    if total > MAX_TOTAL_BYTES {
                                        return Err("material byte budget exceeded".into());
                                    }
                                    let (loaded, skipped) = crate::obj::materials(&data)?;
                                    colors.extend(loaded);
                                    for (name, mut texture) in crate::obj::texture_maps(&data)? {
                                        texture.uri = texture
                                            .uri
                                            .as_deref()
                                            .and_then(|uri| links.companion(&target, uri));
                                        if texture.uri.is_some() {
                                            if obj.textures.len() < 16
                                                || obj.textures.contains_key(&name)
                                            {
                                                obj.textures.insert(name, texture);
                                            } else {
                                                obj.texture_notes.push(
                                                    "Texture omitted: resource limit (16)".into(),
                                                );
                                            }
                                        } else {
                                            obj.texture_notes.push(
                                                "Texture omitted: invalid material texture URL"
                                                    .into(),
                                            );
                                        }
                                    }
                                    if skipped > 0 {
                                        notes.push(Note { severity: Severity::Warning, message: format!("OBJ material: {skipped} unsupported properties (including textures or opacity) omitted") });
                                    }
                                }
                                Err(why) => notes.push(Note {
                                    severity: Severity::Warning,
                                    message: format!(
                                        "OBJ material at {} unavailable: {why}",
                                        links.label(&target)
                                    ),
                                }),
                            }
                        }
                        obj.colors = colors;
                        crate::texture::bake(&mut obj, |uri| {
                            let target = links.companion(url, uri).ok_or("invalid texture URL")?;
                            let data = links
                                .fetch(&target, |_| true)
                                .map_err(|why| format!("texture unavailable: {why}"))?;
                            total = total.saturating_add(data.len());
                            if total > MAX_TOTAL_BYTES {
                                return Err("texture byte budget exceeded".into());
                            }
                            Ok(data)
                        });
                        for message in &obj.texture_notes {
                            notes.push(Note {
                                severity: Severity::Warning,
                                message: message.clone(),
                            });
                        }
                        let colors = obj.colors.clone();
                        if obj.skipped > 0 {
                            notes.push(Note {
                                severity: Severity::Dropped,
                                message: format!(
                                    "Mesh: {} unsupported records/properties omitted (textures, opacity, animations, sparse accessors, extensions, non-triangle modes; STL uses default gray)",
                                    obj.skipped
                                ),
                            });
                        }
                        crate::obj::convert(obj, &colors)
                    })();
                    match converted {
                        Ok((step, open, missing)) => {
                            if open > 0 {
                                notes.push(Note { severity: Severity::Warning, message: format!("Mesh model at {}: {open} non-closed mesh piece(s) retained as shells", links.label(url)) });
                            }
                            if missing > 0 {
                                notes.push(Note { severity: Severity::Warning, message: format!("OBJ: {missing} faces reference unavailable diffuse materials") });
                            }
                            step
                        }
                        Err(why) => {
                            match links {
                                Links::Web(_) => {
                                    *failed.entry((links.label(url), why)).or_default() += 1;
                                }
                                Links::Folder(_) => not_loaded.push((url, why, uses)),
                            }
                            continue;
                        }
                    }
                };
                // The two passes over one board must not give one ID twice.
                let pass = match links {
                    Links::Web(_) => "",
                    Links::Folder(_) => "beside-",
                };
                let id = format!(
                    "linked:file:{pass}{}:{}",
                    got.len().saturating_add(1),
                    links.name(url)
                );
                outcome.models.push(EmbeddedModel {
                    id: id.clone(),
                    name: links.name(url),
                    step,
                });
                got.insert(url.clone(), id);
            }
            Err(why) => match links {
                Links::Web(_) => {
                    let entry = failed.entry((links.label(url), why)).or_default();
                    *entry = entry.saturating_add(1);
                }
                Links::Folder(_) => not_loaded.push((url, why, uses)),
            },
        }
    }
    for p in &mut outcome.board.components {
        for model in &mut p.models {
            if let ModelSource::External { file, .. } = &model.source {
                if let Some(id) = got.get(file) {
                    model.source = ModelSource::Embedded { id: id.clone() };
                }
            }
        }
    }
    for model in &mut outcome.board.free_models {
        if let ModelSource::External { file, .. } = &model.source {
            if let Some(id) = got.get(file) {
                model.source = ModelSource::Embedded { id: id.clone() };
            }
        }
    }
    if !got.is_empty() {
        let count = got.len();
        notes.push(Note {
            severity: Severity::Info,
            message: match links {
                Links::Web(_) => {
                    format!("{count} model(s) linked by URL were downloaded or read from the cache")
                }
                Links::Folder(_) => format!(
                    "{count} model file(s) linked by a relative path were loaded from the board \
                     file's folder"
                ),
            },
        });
    }
    for (link, why, uses) in not_loaded.iter().take(MAX_NAMED) {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "the 3D model file {} was not loaded ({why}); {uses} model(s) are without it",
                quoted(link)
            ),
        });
    }
    if not_loaded.len() > MAX_NAMED {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "and {} more linked 3D model file(s) were not loaded",
                not_loaded.len().saturating_sub(MAX_NAMED)
            ),
        });
    }
    for ((host, why), count) in failed {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "model at {host} couldn't be downloaded ({why}); {count} model(s), the parts use \
                 their generic body"
            ),
        });
    }
    notes
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod texture_tests {
    use super::*;
    use std::{cell::Cell, io::Cursor, rc::Rc};
    struct Images(Rc<Cell<usize>>);
    impl Transport for Images {
        fn get(&self, _: &str, _: Duration) -> Result<Reply, Why> {
            self.0.set(self.0.get() + 1);
            Ok(Reply {
                status: 200,
                location: None,
                body: Box::new(Cursor::new(crate::texture::fixture(
                    image::ImageFormat::Png,
                ))),
            })
        }
    }
    #[test]
    fn texture_resources_share_cache_offline_and_https_rules() {
        let cache = std::env::temp_dir().join(format!("de-texture-cache-{}", std::process::id()));
        let calls = Rc::new(Cell::new(0));
        let online = Downloader::new(
            Box::new(Images(calls.clone())),
            Some(cache.clone()),
            true,
            Limits::default(),
        );
        let url = redirect_target(
            "https://example.test/models/material.mtl",
            "textures/split.png",
        )
        .unwrap();
        assert_eq!(url, "https://example.test/models/textures/split.png");
        let image = online.resource(&url, |_| true).unwrap();
        let offline = Downloader::new(
            Box::new(Images(calls.clone())),
            Some(cache.clone()),
            false,
            Limits::default(),
        );
        assert_eq!(offline.resource(&url, |_| true).unwrap(), image);
        assert_eq!(calls.get(), 1);
        assert_eq!(
            offline.resource("https://example.test/missing.png", |_| true),
            Err(Why::Off)
        );
        assert_eq!(
            online.resource("http://example.test/image.png", |_| true),
            Err(Why::NotHttps)
        );
        assert_eq!(
            online.resource("https://user@example.test/image.png", |_| true),
            Err(Why::Credentials)
        );
        std::fs::remove_dir_all(cache).unwrap();
    }
}
