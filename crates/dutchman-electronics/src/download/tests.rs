//! The download rules, against a scripted transport: nothing here touches a network.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{Cursor, Read};
use std::rc::Rc;

use board_model::{Board, ModelRef, ModelSource, Placement, Point, ReadOutcome, Side};

use super::*;

const STEP: &[u8] = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";

/// What the transport saw, shared with the test.
type Seen = Rc<RefCell<Vec<(String, Duration)>>>;

/// A reply the script gives: status, the `Location`, and the body.
enum Step {
    Reply(u16, Option<&'static str>, Box<dyn Fn() -> Box<dyn Read>>),
    Fail(Why),
}

fn bytes(body: &'static [u8]) -> Box<dyn Fn() -> Box<dyn Read>> {
    Box::new(move || Box::new(Cursor::new(body)))
}

fn ok(body: &'static [u8]) -> Step {
    Step::Reply(200, None, bytes(body))
}

fn redirect(to: &'static str) -> Step {
    Step::Reply(302, Some(to), bytes(b""))
}

struct Script {
    steps: RefCell<VecDeque<Step>>,
    seen: Seen,
}

impl Transport for Script {
    fn get(&self, url: &str, timeout: Duration) -> Result<Reply, Why> {
        self.seen.borrow_mut().push((url.to_string(), timeout));
        match self.steps.borrow_mut().pop_front() {
            Some(Step::Reply(status, location, body)) => Ok(Reply {
                status,
                location: location.map(str::to_string),
                body: body(),
            }),
            Some(Step::Fail(why)) => Err(why),
            None => Err(Why::Network("the script ran out".into())),
        }
    }
}

fn script(steps: Vec<Step>) -> (Script, Seen) {
    let seen: Seen = Rc::default();
    (
        Script {
            steps: RefCell::new(steps.into()),
            seen: Rc::clone(&seen),
        },
        seen,
    )
}

/// A reader that never ends.
struct Endless;

impl Read for Endless {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        buf.fill(b'x');
        Ok(buf.len())
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("de-dl-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn up_to_three_redirects_are_followed_and_a_fourth_is_refused() {
    let (t, seen) = script(vec![
        redirect("https://b.test/1"),
        redirect("https://c.test/2"),
        redirect("https://d.test/3"),
        ok(STEP),
    ]);
    let got = fetch(&t, "https://a.test/0", &Limits::default());
    assert_eq!(got.as_deref(), Ok(STEP));
    assert_eq!(seen.borrow().len(), 4);
    let (t, seen) = script(vec![
        redirect("https://b.test/1"),
        redirect("https://c.test/2"),
        redirect("https://d.test/3"),
        redirect("https://e.test/4"),
        ok(STEP),
    ]);
    assert_eq!(
        fetch(&t, "https://a.test/0", &Limits::default()),
        Err(Why::TooManyRedirects)
    );
    // The fifth address was never asked.
    assert_eq!(seen.borrow().len(), 4);
}

#[test]
fn only_https_is_asked_for_at_every_step() {
    let (t, seen) = script(vec![ok(STEP)]);
    for url in [
        "http://a.test/m.step",
        "ftp://a.test/m.step",
        "file:///etc/passwd",
        "a.test/m.step",
        "",
    ] {
        assert_eq!(
            fetch(&t, url, &Limits::default()),
            Err(Why::NotHttps),
            "{url}"
        );
    }
    assert_eq!(
        fetch(&t, "https://user:secret@a.test/m.step", &Limits::default()),
        Err(Why::Credentials)
    );
    assert!(seen.borrow().is_empty(), "no request for a refused address");
    // A redirect to http is refused and not followed.
    let (t, seen) = script(vec![redirect("http://evil.test/m.step"), ok(STEP)]);
    assert_eq!(
        fetch(&t, "https://a.test/m.step", &Limits::default()),
        Err(Why::NotHttps)
    );
    assert_eq!(seen.borrow().len(), 1);
    // So is one to an address with a user.
    let (t, _) = script(vec![redirect("https://u:p@evil.test/m.step"), ok(STEP)]);
    assert_eq!(
        fetch(&t, "https://a.test/m.step", &Limits::default()),
        Err(Why::Credentials)
    );
}

#[test]
fn redirect_targets_are_resolved_against_the_address_that_answered() {
    let base = "https://h.test/dir/sub/file.step?x=1#f";
    assert_eq!(
        redirect_target(base, "https://o.test/z").as_deref(),
        Some("https://o.test/z")
    );
    assert_eq!(
        redirect_target(base, "//cdn.test/z").as_deref(),
        Some("https://cdn.test/z")
    );
    assert_eq!(
        redirect_target(base, "/root/z").as_deref(),
        Some("https://h.test/root/z")
    );
    assert_eq!(
        redirect_target(base, "next.step").as_deref(),
        Some("https://h.test/dir/sub/next.step")
    );
    assert_eq!(
        redirect_target("https://h.test", "next.step").as_deref(),
        Some("https://h.test/next.step")
    );
    assert_eq!(redirect_target(base, ""), None);
    assert_eq!(redirect_target(base, "bad\r\nHeader: x"), None);
    assert_eq!(redirect_target(base, "1x://nope"), None);
}

#[test]
fn a_redirect_without_a_place_and_a_bad_status_are_failures() {
    let (t, _) = script(vec![Step::Reply(301, None, bytes(b""))]);
    assert_eq!(
        fetch(&t, "https://a.test/m", &Limits::default()),
        Err(Why::BadRedirect)
    );
    for code in [404u16, 403, 500, 304] {
        let (t, _) = script(vec![Step::Reply(code, None, bytes(b""))]);
        assert_eq!(
            fetch(&t, "https://a.test/m", &Limits::default()),
            Err(Why::Status(code))
        );
    }
}

#[test]
fn a_model_over_the_byte_limit_is_refused_and_one_at_it_is_kept() {
    let limits = Limits {
        bytes: 1_000,
        ..Limits::default()
    };
    let (t, _) = script(vec![Step::Reply(200, None, Box::new(|| Box::new(Endless)))]);
    assert_eq!(fetch(&t, "https://a.test/m", &limits), Err(Why::TooBig));
    let (t, _) = script(vec![Step::Reply(
        200,
        None,
        Box::new(|| Box::new(Cursor::new(vec![b'x'; 1_000]))),
    )]);
    assert_eq!(
        fetch(&t, "https://a.test/m", &limits).map(|b| b.len()),
        Ok(1_000)
    );
    let (t, _) = script(vec![Step::Reply(
        200,
        None,
        Box::new(|| Box::new(Cursor::new(vec![b'x'; 1_001]))),
    )]);
    assert_eq!(fetch(&t, "https://a.test/m", &limits), Err(Why::TooBig));
    // The owner's numbers.
    let d = Limits::default();
    assert_eq!(
        (d.redirects, d.bytes, d.timeout),
        (3, 50 << 20, Duration::from_secs(30))
    );
}

#[test]
fn time_runs_out_in_the_request_the_redirects_or_the_reading() {
    // The transport says so.
    let (t, _) = script(vec![Step::Fail(Why::TimedOut)]);
    assert_eq!(
        fetch(&t, "https://a.test/m", &Limits::default()),
        Err(Why::TimedOut)
    );
    // A fake clock expires during the body or between redirects, without sleeping.
    for steps in [vec![ok(STEP)], vec![redirect("https://b.test/1"), ok(STEP)]] {
        let (t, seen) = script(steps);
        let ticks = std::cell::Cell::new(0u64);
        let elapsed = || {
            let tick = ticks.get();
            ticks.set(tick + 1);
            Duration::from_secs(tick * 30)
        };
        assert_eq!(
            fetch_with_clock(&t, "https://a.test/m", &Limits::default(), &elapsed),
            Err(Why::TimedOut)
        );
        assert_eq!(seen.borrow().len(), 1);
    }
    // No time at all: no request.
    let none = Limits {
        timeout: Duration::ZERO,
        ..Limits::default()
    };
    let (t, seen) = script(vec![ok(STEP)]);
    assert_eq!(fetch(&t, "https://a.test/m", &none), Err(Why::TimedOut));
    assert!(seen.borrow().is_empty());
    // Each request is given what is left, never more than the limit.
    let (t, seen) = script(vec![redirect("https://b.test/1"), ok(STEP)]);
    fetch(&t, "https://a.test/0", &Limits::default()).ok();
    assert!(seen
        .borrow()
        .iter()
        .all(|(_, d)| *d <= TIMEOUT && !d.is_zero()));
    // A read that times out is a timeout, any other failure is the network's.
    struct Broken(std::io::ErrorKind);
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
    }
    let (t, _) = script(vec![Step::Reply(
        200,
        None,
        Box::new(|| Box::new(Broken(std::io::ErrorKind::TimedOut))),
    )]);
    assert_eq!(
        fetch(&t, "https://a.test/m", &Limits::default()),
        Err(Why::TimedOut)
    );
    let (t, _) = script(vec![Step::Reply(
        200,
        None,
        Box::new(|| Box::new(Broken(std::io::ErrorKind::ConnectionReset))),
    )]);
    assert!(matches!(
        fetch(&t, "https://a.test/m", &Limits::default()),
        Err(Why::Network(_))
    ));
}

#[test]
fn a_url_is_fetched_once_and_then_read_from_the_cache() {
    let dir = temp("once");
    let url = "https://models.example.test/a/b.step";
    let (t, seen) = script(vec![ok(STEP)]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), true, Limits::default());
    assert_eq!(d.obtain(url).as_deref(), Ok(STEP));
    assert_eq!(seen.borrow().len(), 1);
    // The file is named by the SHA-256 of the URL and holds the bytes.
    let name = "ce5ff4378ed2b930a1f77001d9e037b44f4efa76a39b22fb0231542d2862becb";
    assert_eq!(cache_key(url), name);
    assert_eq!(std::fs::read(dir.join(name)).ok().as_deref(), Some(STEP));
    // The second time makes no request (the script is empty, so a request would fail).
    assert_eq!(d.obtain(url).as_deref(), Ok(STEP));
    assert_eq!(seen.borrow().len(), 1);
    // A fresh downloader on the same folder finds it too.
    let (t2, seen2) = script(vec![]);
    let again = Downloader::new(Box::new(t2), Some(dir.clone()), true, Limits::default());
    assert_eq!(again.obtain(url).as_deref(), Ok(STEP));
    assert!(seen2.borrow().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn with_downloads_off_the_cache_is_still_read_and_nothing_else() {
    let dir = temp("off");
    let url = "https://models.example.test/a/b.step";
    std::fs::create_dir_all(&dir).ok();
    std::fs::write(dir.join(cache_key(url)), STEP).ok();
    let (t, seen) = script(vec![ok(STEP)]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), false, Limits::default());
    assert_eq!(d.obtain(url).as_deref(), Ok(STEP));
    assert_eq!(d.obtain("https://other.test/m.step"), Err(Why::Off));
    assert!(
        seen.borrow().is_empty(),
        "no request while downloads are off"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn failures_and_non_step_answers_are_not_cached() {
    let dir = temp("fail");
    let url = "https://models.example.test/m";
    let (t, _) = script(vec![
        Step::Fail(Why::Network("no route".into())),
        ok(b"v 0 0 0\nv 1 0 0\nf 1 2 3\n"),
        Step::Reply(404, None, bytes(b"")),
        ok(STEP),
    ]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), true, Limits::default());
    assert!(matches!(d.obtain(url), Err(Why::Network(_))));
    assert_eq!(d.obtain(url), Err(Why::NotStep));
    assert_eq!(d.obtain(url), Err(Why::Status(404)));
    assert!(!dir.join(cache_key(url)).exists());
    // The next try still goes out, and succeeds.
    assert_eq!(d.obtain(url).as_deref(), Ok(STEP));
    assert!(dir.join(cache_key(url)).exists());
    // A damaged cache file (not a STEP file) is ignored and fetched again.
    std::fs::write(dir.join(cache_key(url)), b"junk").ok();
    let (t, seen) = script(vec![ok(STEP)]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), true, Limits::default());
    assert_eq!(d.obtain(url).as_deref(), Ok(STEP));
    assert_eq!(seen.borrow().len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_cache_folder_follows_the_platform() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| std::ffi::OsString::from(v))
        }
    };
    let linux = cache_dir_in("linux", &env(&[("HOME", "/home/u")]));
    // Expected paths are joined so the host's separator is used, as the code does.
    let under = |base: &str, parts: &[&str]| {
        let mut p = PathBuf::from(base);
        for part in parts {
            p.push(part);
        }
        Some(p)
    };
    let home_cache = under("/home/u", &[".cache", "dutchman", "models"]);
    assert_eq!(linux, home_cache);
    // "/x/c" is absolute only on Unix hosts; Windows needs a drive or share.
    if cfg!(unix) {
        let xdg = cache_dir_in(
            "linux",
            &env(&[("HOME", "/home/u"), ("XDG_CACHE_HOME", "/x/c")]),
        );
        assert_eq!(xdg, under("/x/c", &["dutchman", "models"]));
    }
    // A relative XDG_CACHE_HOME is ignored, as the specification says.
    let rel = cache_dir_in(
        "linux",
        &env(&[("HOME", "/home/u"), ("XDG_CACHE_HOME", "c")]),
    );
    assert_eq!(rel, home_cache);
    let mac = cache_dir_in("macos", &env(&[("HOME", "/Users/u")]));
    assert_eq!(
        mac,
        under("/Users/u", &["Library", "Caches", "dutchman", "models"])
    );
    let win = cache_dir_in(
        "windows",
        &env(&[("LOCALAPPDATA", "C:\\Users\\u\\AppData\\Local")]),
    );
    assert_eq!(
        win,
        Some(
            PathBuf::from("C:\\Users\\u\\AppData\\Local")
                .join("dutchman")
                .join("models")
        )
    );
    assert_eq!(cache_dir_in("linux", &env(&[])), None);
}

#[test]
fn addresses_are_told_apart_and_named() {
    assert!(is_url("https://a.test/x") && is_url("HTTP://a.test/x"));
    assert!(!is_url("file:///x.step") && !is_url("x.step") && !is_url("C:\\x.step"));
    assert_eq!(host_of("https://user@Models.Test:8443/p?q"), "Models.Test");
    assert_eq!(host_of("http://a.test/x"), "a.test");
    assert_eq!(
        name_of("https://modelcdn.tscircuit.com/assets/C3131.step?uuid=1&x=2"),
        "C3131.step"
    );
    assert_eq!(name_of("https://modules.easyeda.com/qAx/7c47"), "7c47.step");
    assert_eq!(name_of("https://a.test/"), "model.step");
}

fn part(designator: &str, file: &str) -> Placement {
    Placement {
        designator: designator.into(),
        footprint: String::new(),
        at: Point { x: 0.0, y: 0.0 },
        rotation_deg: 0.0,
        side: Side::Top,
        models: vec![ModelRef {
            scale: [1.0; 3],
            name: file.into(),
            source: ModelSource::External {
                file: file.into(),
                checksum: None,
            },
            offset: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: None,
            opacity: None,
        }],
        models_hidden: false,
        footprint_library: None,
        hidden_models: Vec::new(),
        source_kind: String::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: Default::default(),
    }
}

#[test]
fn a_boards_models_are_downloaded_and_the_failures_are_named_by_host() {
    let dir = temp("board");
    let good = "https://cdn.good.test/models/C3131.step?uuid=1";
    let bad = "https://down.bad.test/m/1";
    let http = "http://plain.test/m.step";
    let mut outcome = ReadOutcome {
        board: Board {
            components: vec![
                part("F1", good),
                part("F2", good),
                part("U1", bad),
                part("U2", http),
                part("R1", "local.step"),
            ],
            ..Board::default()
        },
        notes: Vec::new(),
        models: Vec::new(),
        fonts: Vec::new(),
    };
    let (t, seen) = script(vec![ok(STEP), Step::Reply(503, None, bytes(b""))]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), true, Limits::default());
    let notes = resolve(&mut outcome, &d);
    // One download for the two parts that share a URL; the http one was not asked for.
    assert_eq!(seen.borrow().len(), 2);
    assert!(!seen.borrow().iter().any(|(u, _)| u.starts_with("http://")));
    assert_eq!(outcome.models.len(), 1);
    let id = outcome
        .models
        .first()
        .map(|m| m.id.clone())
        .unwrap_or_default();
    assert!(id.starts_with("linked:file:"), "{id}");
    assert_eq!(
        outcome.models.first().map(|m| m.name.as_str()),
        Some("C3131.step")
    );
    let source = |p: &Placement| p.models.first().map(|m| m.source.clone());
    let parts = &outcome.board.components;
    for k in [0, 1] {
        let embedded = ModelSource::Embedded { id: id.clone() };
        assert_eq!(parts.get(k).and_then(source), Some(embedded));
    }
    // The failed ones, and a local file, stay as they were.
    for (k, file) in [(2, bad), (3, http), (4, "local.step")] {
        let link = ModelSource::External {
            file: file.into(),
            checksum: None,
        };
        assert_eq!(parts.get(k).and_then(source), Some(link));
    }
    let said = |needle: &str| notes.iter().any(|n| n.message.contains(needle));
    assert!(
        said("model at down.bad.test couldn't be downloaded"),
        "{notes:?}"
    );
    assert!(
        said("model at plain.test couldn't be downloaded"),
        "{notes:?}"
    );
    assert!(said("the server answered 503") && said("not https"));
    assert!(said("1 model(s) linked by URL were downloaded"));
    assert!(!notes.iter().any(|n| n.message.contains("cdn.good.test")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn offline_every_model_falls_back_with_a_note_and_the_cache_still_serves() {
    let dir = temp("offline");
    let cached = "https://cdn.good.test/a.step";
    std::fs::create_dir_all(&dir).ok();
    std::fs::write(dir.join(cache_key(cached)), STEP).ok();
    let mut outcome = ReadOutcome {
        board: Board {
            components: vec![
                part("A", cached),
                part("B", "https://cdn.other.test/b.step"),
            ],
            ..Board::default()
        },
        notes: Vec::new(),
        models: Vec::new(),
        fonts: Vec::new(),
    };
    let (t, seen) = script(vec![]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), false, Limits::default());
    let notes = resolve(&mut outcome, &d);
    assert!(seen.borrow().is_empty());
    assert_eq!(outcome.models.len(), 1);
    assert!(notes.iter().any(|n| n
        .message
        .contains("model at cdn.other.test couldn't be downloaded")
        && n.message.contains("turned off")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn obj_and_relative_material_are_cached_and_work_offline() {
    let dir = temp("obj-mtl");
    let url = "https://cdn.test/models/part.obj";
    let (t, seen) = script(vec![
        ok(b"mtllib part.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl gold\nf 1 2 3\n"),
        ok(b"newmtl gold\nKd 1 0.5 0\n"),
    ]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), true, Limits::default());
    let fresh = || ReadOutcome {
        board: Board {
            components: vec![part("J1", url)],
            ..Board::default()
        },
        notes: vec![],
        models: vec![],
        fonts: vec![],
    };
    let mut a = fresh();
    let notes = resolve(&mut a, &d);
    assert!(notes
        .iter()
        .any(|n| n.message.contains("retained as shells")));
    assert_eq!(seen.borrow().len(), 2);
    assert_eq!(seen.borrow()[1].0, "https://cdn.test/models/part.mtl");
    let text = String::from_utf8(a.models[0].step.clone()).unwrap();
    assert!(text.contains("COLOUR_RGB('',1.,0.5,0.)"));
    let (t, seen) = script(vec![]);
    let offline = Downloader::new(Box::new(t), Some(dir.clone()), false, Limits::default());
    let mut b = fresh();
    resolve(&mut b, &offline);
    assert_eq!(a.models, b.models);
    assert!(seen.borrow().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn gltf_external_buffer_offline_cache_and_credentials() {
    const GLTF: &[u8] = br#"{"asset":{"version":"2.0"},"buffers":[{"uri":"part.bin","byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":3}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}]}"#;
    let mut data = Vec::new();
    for x in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        data.extend(x.to_le_bytes());
    }
    let (t, seen) = script(vec![
        ok(GLTF),
        Step::Reply(
            200,
            None,
            Box::new(move || Box::new(Cursor::new(data.clone()))),
        ),
    ]);
    let dir = temp("gltf-bin");
    let url = "https://cdn.test/models/part.gltf";
    let fresh = || ReadOutcome {
        board: Board {
            components: vec![part("U1", url)],
            ..Board::default()
        },
        notes: vec![],
        models: vec![],
        fonts: vec![],
    };
    let d = Downloader::new(Box::new(t), Some(dir.clone()), true, Limits::default());
    let mut a = fresh();
    let notes = resolve(&mut a, &d);
    assert_eq!(a.models.len(), 1);
    assert!(notes.iter().any(|n| n.severity == Severity::Warning));
    assert_eq!(seen.borrow()[1].0, "https://cdn.test/models/part.bin");
    let (t, seen) = script(vec![]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), false, Limits::default());
    let mut b = fresh();
    resolve(&mut b, &d);
    assert_eq!(a.models, b.models);
    assert!(seen.borrow().is_empty());
    let mut c = fresh();
    if let ModelSource::External { file, .. } = &mut c.board.components[0].models[0].source {
        *file = "https://user@cdn.test/part.gltf".into();
    }
    let notes = resolve(&mut c, &d);
    assert!(c.models.is_empty());
    assert!(notes.iter().any(|n| n.message.contains("user name")));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn wrl_is_converted_once_and_reused_offline_with_omission_notes() {
    let dir = temp("wrl");
    let url = "https://cdn.test/part.wrl?version=1";
    let (t, seen) = script(vec![ok(b"#VRML V2.0 utf8\nShape { appearance Appearance { material Material { diffuseColor 1 0.5 0 transparency 0.3 } } geometry IndexedFaceSet { coord Coordinate { point [0 0 0 1 0 0 0 1 0] } coordIndex [0 1 2 -1] } }")]);
    let fresh = || ReadOutcome {
        board: Board {
            components: vec![part("U1", url), part("U2", url)],
            ..Board::default()
        },
        notes: vec![],
        models: vec![],
        fonts: vec![],
    };
    let d = Downloader::new(Box::new(t), Some(dir.clone()), true, Limits::default());
    let mut a = fresh();
    let notes = resolve(&mut a, &d);
    assert_eq!(a.models.len(), 1);
    assert_eq!(seen.borrow().len(), 1);
    assert!(notes
        .iter()
        .any(|n| n.message.contains("Material.transparency")));
    assert!(notes
        .iter()
        .any(|n| n.message.contains("retained as shells")));
    assert!(String::from_utf8(a.models[0].step.clone())
        .unwrap()
        .contains("COLOUR_RGB('',1.,0.5,0.)"));
    assert!(a
        .board
        .components
        .iter()
        .all(|p| matches!(p.models[0].source, ModelSource::Embedded { .. })));
    let (t, seen) = script(vec![]);
    let d = Downloader::new(Box::new(t), Some(dir.clone()), false, Limits::default());
    let mut b = fresh();
    resolve(&mut b, &d);
    assert_eq!(a.models, b.models);
    assert!(seen.borrow().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn invalid_and_compressed_wrl_keep_the_link_with_a_reason() {
    for (url, data, reason) in [
        (
            "https://cdn.test/bad.wrl",
            b"#VRML V2.0 utf8\nShape {".as_slice(),
            "truncated",
        ),
        (
            "https://cdn.test/model.wrz",
            b"\x1f\x8b\x00".as_slice(),
            "gzip",
        ),
    ] {
        let (t, seen) = script(vec![ok(data)]);
        let d = Downloader::new(Box::new(t), None, true, Limits::default());
        let mut outcome = ReadOutcome {
            board: Board {
                components: vec![part("U1", url)],
                ..Board::default()
            },
            notes: vec![],
            models: vec![],
            fonts: vec![],
        };
        let notes = resolve(&mut outcome, &d);
        assert!(outcome.models.is_empty());
        assert!(matches!(
            outcome.board.components[0].models[0].source,
            ModelSource::External { .. }
        ));
        assert!(
            notes.iter().any(|n| n.message.contains(reason)),
            "{notes:?}"
        );
        assert_eq!(seen.borrow().len(), 1);
    }
}
