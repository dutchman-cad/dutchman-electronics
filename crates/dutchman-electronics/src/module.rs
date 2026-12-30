//! The module interface Dutchman talks to (dutchman-cad/dutchman#1005): `info --json`,
//! `detect <file> --json` and `layers <file> --json`. Each reply is one JSON object with a `schema` string whose major
//! version is the interface version.

use board_model::Detection;
use serde_json::{json, Value};

/// The module's name: Dutchman runs it as `dutchman electronics ...`.
pub const NAME: &str = "electronics";
/// The name people see.
pub const DISPLAY_NAME: &str = "Dutchman Electronics";
/// The module interface version, equal to the major of every schema below.
pub const INTERFACE: u32 = 1;
/// Schema of the `info --json` reply.
pub const INFO_SCHEMA: &str = "dutchman.module-info/1";
/// Schema of the `detect <file> --json` reply.
pub const DETECT_SCHEMA: &str = "dutchman.module-detect/1";
/// Schema of the `layers <file> --json` reply.
pub const LAYERS_SCHEMA: &str = "dutchman.module-layers/1";
/// The Altium project, listed beside the board formats: `read` opens the board it holds and
/// fills in the project's parameters. It is not an [`board_model::InputFormat`] of its own,
/// since a project is read together with its board file.
#[cfg(feature = "altium")]
const PROJECT: (&str, &str, &str) = ("altium_prjpcb", "Altium PCB project (.PrjPcb)", "prjpcb");

/// The `info --json` reply: who this module is and which formats it reads.
pub fn info() -> Value {
    #[allow(unused_mut)]
    let mut formats: Vec<Value> = crate::formats()
        .iter()
        .map(|f| {
            json!({
                "id": f.id(),
                "name": f.name(),
                "extension": f.extensions().first().copied().unwrap_or_default(),
                "extensions": f.extensions(),
            })
        })
        .collect();
    let mut extensions: Vec<&str> = crate::formats()
        .iter()
        .flat_map(|f| f.extensions().iter().copied())
        .collect();
    #[cfg(feature = "altium")]
    {
        let (id, name, extension) = PROJECT;
        formats.push(json!({
            "id": id,
            "name": name,
            "extension": extension,
            "extensions": [extension],
        }));
        extensions.push(extension);
    }
    extensions.sort_unstable();
    extensions.dedup();
    json!({
        "schema": INFO_SCHEMA,
        "ok": true,
        "name": NAME,
        "display_name": DISPLAY_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "repository": env!("CARGO_PKG_REPOSITORY"),
        "interface": INTERFACE,
        "extensions": extensions,
        "formats": formats,
        // Commands besides info, detect and read, so a host can tell whether this module has
        // them: `layers` lists a board's layers for a `--layer` mapping.
        "commands": {
            "layers": {
                "usage": "layers <file> [--board NAME] [--layer NAME=ROLE]... [--layer-map FILE] --json",
                "schema": LAYERS_SCHEMA,
                "formats": layer_formats(),
            },
        },
        "read_options": {
            "bodies": {
                "values": crate::package::Bodies::OPTIONS.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
                "default": crate::package::Bodies::default().name(),
            },
            "copper": {
                "values": crate::overlay::Copper::OPTIONS.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
                "default": crate::overlay::Copper::default().name(),
            },
            "mask": {
                "values": crate::overlay::Mask::OPTIONS.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
                "default": crate::overlay::Mask::default().name(),
            },
            "mask_color": { "flag": "--mask-color", "values": crate::look::color_names(), "syntax": "#rrggbb" },
            "silk_color": { "flag": "--silk-color", "values": crate::look::color_names(), "syntax": "#rrggbb" },
            "finish": { "flag": "--finish", "values": crate::look::finish_names() },
            "silk_from": { "flag": "--silk-from", "values": crate::look::SILK_FROM, "default": "auto" },
            "part_text": { "flag": "--part-text", "values": crate::look::PART_TEXT, "default": "names" },
            "model_map": { "flag": "--model-map", "format": "csv" },
            "module_map": { "flag": "--module-map", "format": "csv" },
            "heatsink_map": { "flag": "--heatsink-map", "format": "csv" },
            "fail_on_boxes": { "flag": "--fail-on-boxes" },
            "layer": { "flag": "--layer", "repeatable": true, "syntax": "layer=role", "roles": ["silkscreen-top", "silkscreen-bottom", "copper-<n or name>", "mask-top", "mask-bottom", "paste-top", "paste-bottom", "plated-holes", "unplated-holes", "mechanical", "none"] },
            "layer_map": { "flag": "--layer-map", "format": "text", "syntax": "layer = role" },
            "accept_model": { "values": crate::package::AcceptModels::FORMATS },
            "accept_overlay": { "values": crate::package::Accept::KINDS },
            // Models a tscircuit board links by URL are downloaded unless this is given (or
            // DUTCHMAN_NO_DOWNLOADS=1); the cache is read either way.
            "no_downloads": { "flag": "--no-downloads", "environment": "DUTCHMAN_NO_DOWNLOADS" },
        },
    })
}

/// The ids of the formats `layers` lists, with the Altium project when Altium is one of them.
fn layer_formats() -> Vec<&'static str> {
    #[allow(unused_mut)]
    let mut ids: Vec<&'static str> = crate::formats()
        .iter()
        .filter(|f| f.lists_layers())
        .map(|f| f.id())
        .collect();
    // Gerber lists layers through the command's set path, rather than InputFormat::layers.
    #[cfg(feature = "gerber")]
    ids.push(board_model::InputFormat::id(&gerber::Gerber));
    // An ODB++ job lists its layers through the command's folder and ZIP path.
    #[cfg(feature = "odbpp")]
    ids.push(board_model::InputFormat::id(&odbpp::Odbpp));
    // So does a LibrePCB project.
    #[cfg(feature = "librepcb")]
    ids.push(board_model::InputFormat::id(&librepcb::LibrePcb));
    #[cfg(feature = "altium")]
    if ids.contains(&board_model::InputFormat::id(&altium_pcbdoc::Altium)) {
        ids.push(PROJECT.0);
    }
    ids
}

/// The `layers <file> --json` reply: the format's id and one entry per layer, in the file's
/// order (stack order where the file has one). `side` is `top`, `bottom` or `null`; `kind`,
/// `pair` and `user_name` are `null` when the file gives none. `purpose` is the key a `purpose:`
/// layer mapping takes (`Courtyard`, `Body3D`; with the side it maps `purpose:CourtyardTop`),
/// `null` for a layer with no purpose or one a mapping cannot name. A Gerber set's drill files
/// are of kind `drill` and take `plated-holes` or `unplated-holes`. A Gerber set and an ODB++
/// job also give `role_source`: for ODB++ the layer's matrix row, context and polarity, and what
/// the reader does with it. Shared Gerber roles add `shared_role` to the affected rows and
/// a `hint` sentence to the reply; neither is added when there is no conflict.
pub fn layers(format: &str, listed: &[board_model::LayerListing]) -> Value {
    let side = |s: Option<board_model::Side>| match s {
        Some(board_model::Side::Top) => Value::from("top"),
        Some(board_model::Side::Bottom) => Value::from("bottom"),
        None => Value::Null,
    };
    let shared = crate::layer_conflicts::shared_roles(format, listed);
    let layers: Vec<Value> = listed
        .iter()
        .map(|l| {
            // A Gerber set's files say where each role came from in `role_source`; its drill
            // files of unknown plating are of kind `drill` and take a hole role.
            let gerber = matches!(format, "gerber_x2" | "odbpp");
            let mut row = json!({
                "name": l.name,
                "drawn_as": l.drawn_as.name(),
                "side": side(l.side),
                "kind": l.kind,
                "pair": l.pair,
                "user_name": l.user_name,
                "purpose": l.purpose.as_ref().and_then(board_model::LayerPurpose::key),
                "counts": {
                    "lines": l.counts.lines,
                    "arcs": l.counts.arcs,
                    "areas": l.counts.areas,
                    "texts": l.counts.texts,
                    "pads": l.counts.pads,
                    "bodies": l.counts.bodies,
                    "vias": l.counts.vias,
                },
            });
            if gerber {
                if let Some(map) = row.as_object_mut() {
                    map.insert("role_source".into(), json!(l.role_source));
                }
            }
            if let Some(role) = shared.get(&l.name) {
                if let Some(map) = row.as_object_mut() {
                    map.insert("shared_role".into(), json!(role));
                }
            }
            row
        })
        .collect();
    let mut reply = json!({
        "schema": LAYERS_SCHEMA,
        "ok": true,
        "format": format,
        "layers": layers,
    });
    if !shared.is_empty() {
        if let Some(map) = reply.as_object_mut() {
            map.insert("hint".into(), json!(crate::layer_conflicts::HINT));
        }
    }
    reply
}

/// How sure a file is an Altium project: its name, and a first section `[Design]` (after any
/// white space, as the project reader accepts it).
#[cfg(feature = "altium")]
fn project(head: &[u8], extension: Option<&str>) -> Detection {
    let named = extension.is_some_and(|e| e.eq_ignore_ascii_case(PROJECT.2));
    let text = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    match (named, text.trim_ascii_start().starts_with(b"[Design]")) {
        (true, true) => Detection::Yes,
        (true, false) => Detection::MaybeByName,
        (false, _) => Detection::No,
    }
}

/// The `detect <file> --json` reply for a file's first bytes and extension.
pub fn detect(head: &[u8], extension: Option<&str>) -> Value {
    #[allow(unused_mut)]
    let mut best: Option<(&'static str, Detection)> = None;
    #[cfg(feature = "altium")]
    match project(head, extension) {
        Detection::No => {}
        found => best = Some((PROJECT.0, found)),
    }
    for format in crate::formats() {
        let detection = format.detect(head, extension);
        let better = match (best, detection) {
            (_, Detection::No) => false,
            (None, _) => true,
            (Some((_, Detection::MaybeByName)), Detection::Yes) => true,
            _ => false,
        };
        if better {
            best = Some((format.id(), detection));
        }
    }
    let (format, word) = match best {
        Some((id, Detection::Yes)) => (Value::from(id), "yes"),
        Some((id, Detection::MaybeByName)) => (Value::from(id), "maybe_by_name"),
        _ => (Value::Null, "no"),
    };
    json!({
        "schema": DETECT_SCHEMA,
        "ok": true,
        "detection": word,
        "format": format,
    })
}

/// The `detect <file> --json` reply for a ZIP, read whole: `yes` and `librepcb`, `odbpp`, or
/// `gerber_x2` when it holds a LibrePCB project, an ODB++ job, or a Gerber set, else `no`. A `message` says what was found when it is not a Gerber set, or that
/// `read` needs `--entry` when the ZIP holds more than one candidate.
pub fn detect_zip(bytes: &[u8]) -> Value {
    #[cfg(feature = "librepcb")]
    if crate::librepcb_project::archive_holds_project(bytes) {
        return detected("librepcb");
    }
    #[cfg(feature = "odbpp")]
    match crate::odb_job::archive_holds_job(bytes) {
        Ok(true) => return detected("odbpp"),
        Err(message) => return detect_zip_error(&message),
        Ok(false) => {}
    }
    #[cfg(feature = "gerber")]
    {
        use crate::gerber_set::NoEntry;
        let (yes, message) = match crate::gerber_set::zip_entry(bytes) {
            Ok(_) => (true, None),
            Err(NoEntry::Choose(m)) => (true, Some(m)),
            Err(NoEntry::NotASet(m) | NoEntry::Broken(m)) => (false, Some(m)),
        };
        let mut reply = json!({
            "schema": DETECT_SCHEMA,
            "ok": true,
            "detection": if yes { "yes" } else { "no" },
            "format": if yes { Value::from(board_model::InputFormat::id(&gerber::Gerber)) } else { Value::Null },
        });
        if let (Some(message), Some(map)) = (message, reply.as_object_mut()) {
            map.insert("message".into(), Value::from(message));
        }
        reply
    }
    #[cfg(not(feature = "gerber"))]
    {
        let _ = bytes;
        detect_zip_error("this build reads no Gerber sets, so no ZIP")
    }
}

/// A `yes` reply for a format found by its contents.
#[cfg(any(feature = "odbpp", feature = "librepcb"))]
fn detected(format: &str) -> Value {
    json!({
        "schema": DETECT_SCHEMA,
        "ok": true,
        "detection": "yes",
        "format": format,
    })
}

/// The `detect <folder> --json` reply for a folder that holds an ODB++ job (`matrix/matrix` and
/// `misc/info`, in it or in its one subfolder): `yes` and `odbpp`, or `no` with the reason when
/// it holds several. A path to a LibrePCB project (its folder, its `.lpp` file, or the `board.lp`
/// of one of its boards) gives `yes` and `librepcb`. `None` for any other path, which `detect`
/// looks into itself.
pub fn detect_dir(path: &std::path::Path) -> Option<Value> {
    #[cfg(feature = "librepcb")]
    if crate::librepcb_project::root_of(path).is_some() {
        return Some(detected("librepcb"));
    }
    #[cfg(feature = "odbpp")]
    {
        match crate::odb_job::locate_dir(path) {
            Ok(Some(_)) => Some(detected("odbpp")),
            Ok(None) => None,
            Err(message) => Some(detect_zip_error(&message)),
        }
    }
    #[cfg(not(feature = "odbpp"))]
    {
        let _ = path;
        None
    }
}

/// The `detect` reply for a ZIP that is not looked into: `no`, with the reason as `message`.
pub fn detect_zip_error(message: &str) -> Value {
    json!({
        "schema": DETECT_SCHEMA,
        "ok": true,
        "detection": "no",
        "format": Value::Null,
        "message": message,
    })
}

/// A failure reply in the same shape, for when a command cannot run at all.
pub fn error(schema: &str, message: &str) -> Value {
    json!({ "schema": schema, "ok": false, "error": message })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_names_the_module_and_its_interface() {
        let v = info();
        #[cfg(feature = "tscircuit")]
        assert!(v["commands"]["layers"]["formats"]
            .as_array()
            .unwrap()
            .contains(&json!("tscircuit_circuit_json")));
        assert_eq!(v["schema"], "dutchman.module-info/1");
        assert_eq!(v["ok"], true);
        assert_eq!(v["name"], "electronics");
        assert_eq!(v["display_name"], "Dutchman Electronics");
        assert_eq!(v["interface"], 1);
        assert_eq!(v["read_options"]["layer"]["repeatable"], true);
        assert_eq!(v["read_options"]["layer_map"]["flag"], "--layer-map");
        assert_eq!(
            v["read_options"]["accept_model"]["values"],
            json!(["sldprt", "iges", "parasolid_text"])
        );
        assert_eq!(
            v["read_options"]["bodies"],
            json!({"values": ["standard", "file", "none"], "default": "standard"})
        );
        assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            v["repository"],
            "https://github.com/dutchman-cad/dutchman-electronics"
        );
    }

    #[test]
    fn info_advertises_layer_formats() {
        let expected: Vec<&str> = [
            ("altium_pcbdoc", cfg!(feature = "altium")),
            ("kicad_pcb", cfg!(feature = "kicad")),
            ("tscircuit_circuit_json", cfg!(feature = "tscircuit")),
            ("eagle_brd", cfg!(feature = "eagle")),
            ("ipc2581", cfg!(feature = "ipc2581")),
            ("gencad", cfg!(feature = "gencad")),
            ("gerber_x2", cfg!(feature = "gerber")),
            ("odbpp", cfg!(feature = "odbpp")),
            ("librepcb", cfg!(feature = "librepcb")),
            ("altium_prjpcb", cfg!(feature = "altium")),
        ]
        .into_iter()
        .filter_map(|(id, built)| built.then_some(id))
        .collect();
        assert_eq!(info()["commands"]["layers"]["formats"], json!(expected));
    }

    #[test]
    fn schema_major_equals_interface() {
        for schema in [INFO_SCHEMA, DETECT_SCHEMA, LAYERS_SCHEMA] {
            let major = schema
                .rsplit('/')
                .next()
                .and_then(|m| m.parse::<u32>().ok());
            assert_eq!(major, Some(INTERFACE), "{schema}");
        }
    }

    #[cfg(all(
        feature = "altium",
        feature = "kicad",
        feature = "tscircuit",
        feature = "gerber",
        feature = "eagle",
        feature = "ipc2581",
        feature = "odbpp",
        feature = "easyeda",
        feature = "librepcb",
        feature = "gencad",
        feature = "fritzing"
    ))]
    #[test]
    fn info_lists_altium_and_kicad() {
        let v = info();
        assert_eq!(
            v["extensions"],
            json!([
                "brd",
                "cad",
                "circuit.json",
                "fz",
                "fzz",
                "gbr",
                "gbrjob",
                "json",
                "kicad_pcb",
                "pcbdoc",
                "prjpcb",
                "tsx",
                "xml"
            ])
        );
        assert_eq!(v["formats"][1]["id"], "kicad_pcb");
        assert_eq!(v["formats"][1]["extension"], "kicad_pcb");
        assert_eq!(v["formats"][1]["name"], "KiCad PCB (.kicad_pcb)");
        assert_eq!(v["formats"][0]["id"], "altium_pcbdoc");
        assert_eq!(v["formats"][0]["extension"], "pcbdoc");
        assert_eq!(v["formats"][0]["name"], "Altium PCB document (.PcbDoc)");
        assert_eq!(v["formats"][2]["id"], "tscircuit_circuit_json");
        assert_eq!(v["formats"][2]["extension"], "circuit.json");
        assert_eq!(
            v["formats"][2]["name"],
            "tscircuit Circuit JSON (.circuit.json)"
        );
        assert_eq!(v["formats"][3]["id"], "gerber_x2");
        assert_eq!(v["formats"][3]["extension"], "gbrjob");
        assert_eq!(v["formats"][3]["extensions"], json!(["gbrjob", "gbr"]));
        assert_eq!(
            v["formats"][3]["name"],
            "Gerber X2 fab outputs (.gbrjob, .gbr)"
        );
        assert_eq!(v["formats"][4]["id"], "eagle_brd");
        assert_eq!(v["formats"][4]["extensions"], json!(["brd"]));
        assert_eq!(v["formats"][5]["id"], "ipc2581");
        assert_eq!(v["formats"][6]["id"], "odbpp");
        assert_eq!(v["formats"][6]["extensions"], json!([]));
        assert_eq!(v["formats"][7]["id"], "easyeda_std");
        assert_eq!(v["formats"][7]["extensions"], json!(["json"]));
        assert_eq!(v["formats"][8]["id"], "librepcb");
        assert_eq!(v["formats"][8]["extensions"], json!([]));
        assert_eq!(v["formats"][9]["id"], "gencad");
        assert_eq!(v["formats"][9]["extensions"], json!(["cad"]));
        assert_eq!(v["formats"][10]["id"], "fritzing");
        assert_eq!(v["formats"][10]["extensions"], json!(["fzz", "fz"]));
        assert_eq!(v["formats"][11]["id"], "altium_prjpcb");
        assert_eq!(v["formats"][11]["extension"], "prjpcb");
        assert_eq!(v["formats"][11]["name"], "Altium PCB project (.PrjPcb)");
    }

    #[cfg(feature = "gerber")]
    #[test]
    fn detect_gerber_by_contents_and_by_name() {
        let job = detect(
            b"{
  \"Header\": {
",
            Some("gbrjob"),
        );
        assert_eq!(job["detection"], "yes");
        assert_eq!(job["format"], "gerber_x2");
        let layer = detect(
            b"%TF.FileFunction,Copper,L1,Top*%
%FSLAX46Y46*%",
            Some("GTL"),
        );
        assert_eq!(layer["detection"], "yes");
        assert_eq!(layer["format"], "gerber_x2");
        let maybe = detect(b"text", Some("gbr"));
        assert_eq!(maybe["detection"], "maybe_by_name");
        assert_eq!(maybe["format"], "gerber_x2");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn detect_by_name_and_contents() {
        let ole = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
        let yes = detect(&ole, Some("PcbDoc"));
        assert_eq!(yes["detection"], "yes");
        assert_eq!(yes["format"], "altium_pcbdoc");
        let maybe = detect(b"text", Some("pcbdoc"));
        assert_eq!(maybe["detection"], "maybe_by_name");
        let no = detect(b"text", Some("txt"));
        assert_eq!(no["detection"], "no");
        assert_eq!(no["format"], Value::Null);
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn detect_kicad_by_contents_and_by_name() {
        let yes = detect(b"(kicad_pcb (version 20241229)", Some("kicad_pcb"));
        assert_eq!(yes["detection"], "yes");
        assert_eq!(yes["format"], "kicad_pcb");
        let by_content = detect(b"\n(kicad_pcb (version 20241229)", None);
        assert_eq!(by_content["detection"], "yes");
        let maybe = detect(b"text", Some("KiCad_PCB"));
        assert_eq!(maybe["detection"], "maybe_by_name");
        assert_eq!(maybe["format"], "kicad_pcb");
    }

    #[cfg(feature = "altium")]
    #[test]
    fn detect_a_project() {
        let yes = detect(b"\xEF\xBB\xBF[Design]\r\nVersion=1.0", Some("PrjPcb"));
        assert_eq!(yes["detection"], "yes");
        assert_eq!(yes["format"], "altium_prjpcb");
        let maybe = detect(b"something else", Some("prjpcb"));
        assert_eq!(maybe["detection"], "maybe_by_name");
        assert_eq!(detect(b"[Design]", Some("txt"))["detection"], "no");
        let indented = detect(b"\xEF\xBB\xBF\r\n  [Design]\r\n", Some("PrjPcb"));
        assert_eq!(indented["detection"], "yes");
    }

    #[test]
    fn errors_say_not_ok() {
        let e = error(INFO_SCHEMA, "boom");
        assert_eq!(e["ok"], false);
        assert_eq!(e["error"], "boom");
    }
}
