//! Semantic validation: references, ownership, numbers, curves, regions, stack order, spans,
//! resources, rules, and transforms. Shape (types and closed fields) is the schema's job; this
//! module checks what a schema cannot. `check` does not certify electrical or fabrication
//! correctness.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use dutchman_board_core::{Budget, BudgetExceeded, Finding, Note, Registry, Stage, WorkMeter};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::annotations::*;
use crate::common::*;
use crate::design::*;
use crate::document::*;
use crate::geometry::*;
use crate::layers::*;
use crate::nearby::Inside;
use crate::pads::*;
use crate::routing::*;

/// The most straight pieces of one arc where we look at a contour more closely.
const MAX_ARC_POINTS: usize = 1024;

/// Findings plus the notes validation derives (unresolved fonts, stale fills, opaque rules).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CheckReport {
    pub report_version: String,
    pub findings: Vec<Finding>,
    pub notes: Vec<Note>,
}

/// Validates a document and returns the findings. Fails only when a budget is exceeded.
pub fn validate(doc: &Document, budget: &Budget) -> Result<Vec<Finding>, BudgetExceeded> {
    Ok(check(doc, budget)?.findings)
}

/// Validates a document and returns findings and derived notes, sorted for determinism.
pub fn check(doc: &Document, budget: &Budget) -> Result<CheckReport, BudgetExceeded> {
    let mut v = V {
        findings: Vec::new(),
        notes: Vec::new(),
        meter: WorkMeter::new(budget),
        exceeded: None,
        tol: doc.tolerances.linear,
        budget,
        total_bytes: 0,
        report_bytes: 0,
        drill_ids: BTreeSet::new(),
        backdrill_refs: Vec::new(),
    };
    v.document(doc);
    if let Some(e) = v.exceeded {
        return Err(e);
    }
    v.findings.sort();
    v.findings.dedup();
    v.notes.sort_by(|a, b| {
        (&a.code, &a.objects, &a.field_paths).cmp(&(&b.code, &b.objects, &b.field_paths))
    });
    Ok(CheckReport {
        report_version: dutchman_board_core::REPORT_VERSION.to_string(),
        findings: v.findings,
        notes: v.notes,
    })
}

struct V<'a> {
    findings: Vec<Finding>,
    notes: Vec<Note>,
    meter: WorkMeter,
    exceeded: Option<BudgetExceeded>,
    tol: f64,
    budget: &'a Budget,
    total_bytes: u64,
    /// Bytes of the findings and notes kept so far.
    report_bytes: u64,
    drill_ids: BTreeSet<String>,
    backdrill_refs: Vec<(String, String, String)>,
}

/// Most characters of one ID that a path repeats. Every path below an object repeats its ID, so
/// a longer ID is shortened: the report then grows with the document, not with its square.
const MAX_SEGMENT_CHARS: usize = 256;

/// Points evaluated per curve: two endpoints and the 25 samples of a contour.
const CURVE_EVALUATIONS: u64 = 27;

/// `base` with one more segment, escaped as in a JSON pointer. Validation builds a path for
/// nearly every field it looks at, so this allocates only once for an ID of ordinary length.
fn j(base: &str, seg: &str) -> String {
    let end = seg
        .char_indices()
        .nth(MAX_SEGMENT_CHARS)
        .map(|(end, _)| end);
    let kept = end.and_then(|end| seg.get(..end)).unwrap_or(seg);
    let mut path = String::with_capacity(base.len().saturating_add(kept.len()).saturating_add(1));
    path.push_str(base);
    path.push('/');
    for c in kept.chars() {
        match c {
            '~' => path.push_str("~0"),
            '/' => path.push_str("~1"),
            c => path.push(c),
        }
    }
    if end.is_some() {
        path.push_str(&format!("...({} bytes)", seg.len()));
    }
    path
}

fn ji(base: &str, index: usize) -> String {
    format!("{base}/{index}")
}

/// Whether a coordinate has a finding.
fn bad_coordinate(v: f64) -> bool {
    !v.is_finite() || v.abs() > COORDINATE_LIMIT
}

fn bad_point(p: &Point) -> bool {
    bad_coordinate(p.x) || bad_coordinate(p.y)
}

/// Whether [`V::curve`] would find nothing wrong with a curve. It answers only for the common
/// kinds; every other kind gets `false` and the full check.
fn plainly_sound(c: &Curve) -> bool {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    match c {
        Curve::Line { start, end } => !bad_point(start) && !bad_point(end) && start != end,
        Curve::Circle { center, radius } => !bad_point(center) && positive(*radius),
        Curve::Arc {
            center,
            radius,
            start_angle,
            sweep,
        } => {
            !bad_point(center)
                && positive(*radius)
                && start_angle.is_finite()
                && sweep.is_finite()
                && *sweep != 0.0
                && sweep.abs() <= 360.0
        }
        _ => false,
    }
}

fn is_hex_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[derive(Clone, Copy)]
enum Closure {
    Open,
    Closed,
}

impl V<'_> {
    fn err(&mut self, code: &str, path: &str, msg: impl Into<String>) {
        let finding = Finding::new(code, path, msg);
        let text = finding.code.len() + finding.path.len() + finding.message.len();
        if self.keep(text + std::mem::size_of::<Finding>()) {
            self.findings.push(finding);
        }
    }

    fn note(&mut self, note: Note) {
        let lists = note.objects.iter().chain(&note.field_paths);
        let text = note.code.len() + note.message.len() + lists.map(String::len).sum::<usize>();
        if self.keep(text + std::mem::size_of::<Note>()) {
            self.notes.push(note);
        }
    }

    /// Counts one report entry against the output limit; false once the report is too large.
    fn keep(&mut self, bytes: usize) -> bool {
        if self.exceeded.is_some() {
            return false;
        }
        self.report_bytes = self.report_bytes.saturating_add(bytes as u64);
        let allowed = self.budget.max_output_bytes;
        if self.report_bytes > allowed {
            self.exceeded = Some(BudgetExceeded {
                limit: "max_output_bytes".into(),
                allowed,
                requested: self.report_bytes,
            });
            return false;
        }
        true
    }

    fn spend(&mut self, n: u64) -> bool {
        if self.exceeded.is_some() {
            return false;
        }
        if let Err(e) = self.meter.spend(n) {
            self.exceeded = Some(e);
            return false;
        }
        true
    }

    /// The answer of a metered test, or `None` once the budget is spent.
    fn answer<T>(
        &mut self,
        test: impl FnOnce(&mut WorkMeter) -> Result<T, BudgetExceeded>,
    ) -> Option<T> {
        if self.exceeded.is_some() {
            return None;
        }
        match test(&mut self.meter) {
            Ok(answer) => Some(answer),
            Err(e) => {
                self.exceeded = Some(e);
                None
            }
        }
    }

    // ----- numbers -----
    fn fin(&mut self, path: &str, v: f64) -> bool {
        if v.is_finite() {
            true
        } else {
            self.err("number.not_finite", path, "number is not finite");
            false
        }
    }

    fn pos(&mut self, path: &str, v: f64) {
        if self.fin(path, v) && v <= 0.0 {
            self.err(
                "dimension.not_positive",
                path,
                "dimension must be greater than zero",
            );
        }
    }

    fn nonneg(&mut self, path: &str, v: f64) {
        if self.fin(path, v) && v < 0.0 {
            self.err("number.out_of_range", path, "value must not be negative");
        }
    }

    fn opt_pos(&mut self, path: &str, v: Option<f64>) {
        if let Some(v) = v {
            self.pos(path, v);
        }
    }

    fn opt_nonneg(&mut self, path: &str, v: Option<f64>) {
        if let Some(v) = v {
            self.nonneg(path, v);
        }
    }

    fn unit_range(&mut self, path: &str, v: f64) {
        if self.fin(path, v) && !(0.0..=1.0).contains(&v) {
            self.err("number.out_of_range", path, "value must be within [0, 1]");
        }
    }

    fn coord(&mut self, path: &str, v: f64) {
        if self.fin(path, v) && v.abs() > COORDINATE_LIMIT {
            self.err("coordinate.range", path, "coordinate exceeds 100,000 mm");
        }
    }

    fn point(&mut self, path: &str, p: &Point) {
        // The paths are built only when there is something to report.
        if bad_point(p) {
            self.coord(&j(path, "x"), p.x);
            self.coord(&j(path, "y"), p.y);
        }
    }

    fn id(&mut self, path: &str, id: &str) {
        if id.is_empty() {
            self.err("id.empty", path, "ID must not be empty");
        }
    }

    fn digest(&mut self, path: &str, d: &str) {
        if !is_hex_digest(d) {
            self.err(
                "resource.digest_format",
                path,
                "digest must be 64 lowercase hexadecimal digits",
            );
        }
    }

    // ----- document -----
    fn document(&mut self, doc: &Document) {
        if doc.format != FORMAT {
            self.err(
                "document.format",
                "/format",
                format!("format must be {FORMAT}"),
            );
        }
        if doc.format_version != FORMAT_VERSION {
            self.err(
                "document.version",
                "/format_version",
                format!("only version {FORMAT_VERSION} is supported"),
            );
        }
        if doc.units != Units::default() {
            self.err(
                "document.units",
                "/units",
                "units must be millimeter and degree",
            );
        }
        for (name, v) in [
            ("linear", doc.tolerances.linear),
            ("angular", doc.tolerances.angular),
        ] {
            if !(v.is_finite() && v > 0.0) {
                self.err(
                    "document.tolerance",
                    &j("/tolerances", name),
                    "tolerance must be finite and positive",
                );
            }
        }
        self.id("/project/id", &doc.project.id);
        for (key, ext) in &doc.extensions {
            let path = j("/extensions", key);
            let ok = key.split('.').count() >= 2
                && key.split('.').all(|p| {
                    !p.is_empty()
                        && p.bytes().all(|b| {
                            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'
                        })
                });
            if !ok {
                self.err(
                    "extension.name",
                    &path,
                    "extension key must be namespaced, like vendor.feature",
                );
            }
            if ext.version.is_empty() {
                self.err(
                    "extension.name",
                    &j(&path, "version"),
                    "extension must declare its version",
                );
            }
            if ext.required {
                self.err(
                    "extension.required_unknown",
                    &path,
                    "a required extension is not understood",
                );
            }
        }
        let registry = Registry::core();
        for (i, note) in doc.notes.iter().enumerate() {
            if let Err(e) = registry.check_note(note) {
                self.err("note.invalid", &ji("/notes", i), e.to_string());
            }
        }
        for (id, res) in &doc.resources {
            self.resource(id, res);
        }
        for (i, rec) in doc.source_fidelity.iter().enumerate() {
            self.fidelity(doc, i, rec);
        }
        let mut seen = BTreeSet::new();
        for (i, rec) in doc.source_fidelity.iter().enumerate() {
            if !seen.insert(rec.id.as_str()) {
                self.err(
                    "id.duplicate",
                    &j(&ji("/source_fidelity", i), "id"),
                    "duplicate source-fidelity ID",
                );
            }
        }
        for (id, board) in &doc.boards {
            let path = j("/boards", id);
            self.id(&path, id);
            self.board(doc, &path, board);
            if self.exceeded.is_some() {
                return;
            }
        }
    }

    fn resource(&mut self, id: &str, res: &Resource) {
        let path = j("/resources", id);
        self.id(&path, id);
        if res.media_type.is_empty() {
            self.err(
                "id.empty",
                &j(&path, "media_type"),
                "media type must not be empty",
            );
        }
        self.digest(&j(&path, "sha256"), &res.sha256);
        match &res.data {
            ResourceData::Embedded { base64 } => {
                let dpath = j(&j(&path, "data"), "base64");
                if let Some(raw) = self.decode_bytes(&dpath, base64, res.byte_length) {
                    if raw.len() as u64 != res.byte_length {
                        self.err(
                            "resource.length",
                            &dpath,
                            "embedded bytes do not have the declared length",
                        );
                    }
                    if is_hex_digest(&res.sha256) && hex(&Sha256::digest(&raw)) != res.sha256 {
                        self.err(
                            "resource.digest",
                            &dpath,
                            "embedded bytes do not have the declared SHA-256",
                        );
                    }
                }
            }
            ResourceData::Linked { uri } => {
                if uri.is_empty() {
                    self.err(
                        "id.empty",
                        &j(&j(&path, "data"), "uri"),
                        "link must not be empty",
                    );
                }
                self.note(
                    Note::new(
                        "resource.unresolved",
                        Stage::Check,
                        "resource is linked, not embedded; nothing was fetched",
                    )
                    .with_object(id)
                    .with_path(path.clone()),
                );
            }
        }
    }

    /// Decodes base64 within the budget, or records a finding. `None` on any failure.
    fn decode_bytes(&mut self, path: &str, text: &str, declared: u64) -> Option<Vec<u8>> {
        let max = self.budget.max_resource_bytes;
        let estimate = (text.len() as u64).saturating_div(4).saturating_mul(3);
        for needed in [declared, estimate] {
            if needed > max {
                self.exceeded.get_or_insert(BudgetExceeded {
                    limit: "max_resource_bytes".into(),
                    allowed: max,
                    requested: needed,
                });
                return None;
            }
        }
        self.total_bytes = self.total_bytes.saturating_add(estimate);
        if self.total_bytes > self.budget.max_total_resource_bytes {
            self.exceeded.get_or_insert(BudgetExceeded {
                limit: "max_total_resource_bytes".into(),
                allowed: self.budget.max_total_resource_bytes,
                requested: self.total_bytes,
            });
            return None;
        }
        match base64::engine::general_purpose::STANDARD.decode(text) {
            Ok(raw) => Some(raw),
            Err(_) => {
                self.err(
                    "resource.encoding",
                    path,
                    "bytes are not canonical padded base64",
                );
                None
            }
        }
    }

    fn fidelity(&mut self, doc: &Document, i: usize, rec: &SourceFidelity) {
        let path = ji("/source_fidelity", i);
        self.id(&j(&path, "id"), &rec.id);
        if let Some(d) = &rec.input_digest {
            self.digest(&j(&path, "input_digest"), d);
        }
        if let (Some(o), Some(l)) = (rec.offset, rec.length) {
            if o.checked_add(l).is_none() {
                self.err(
                    "number.out_of_range",
                    &j(&path, "offset"),
                    "offset plus length overflows",
                );
            }
        }
        if let Some(r) = &rec.retained {
            let rpath = j(&path, "retained");
            self.digest(&j(&rpath, "sha256"), &r.sha256);
            let declared = rec.length.unwrap_or(0);
            if let Some(raw) = self.decode_bytes(&j(&rpath, "base64"), &r.base64, declared) {
                if is_hex_digest(&r.sha256) && hex(&Sha256::digest(&raw)) != r.sha256 {
                    self.err(
                        "resource.digest",
                        &j(&rpath, "base64"),
                        "retained bytes do not have the declared SHA-256",
                    );
                }
                if rec.length.is_some_and(|l| l != raw.len() as u64) {
                    self.err(
                        "resource.length",
                        &j(&rpath, "base64"),
                        "retained bytes do not have the recorded length",
                    );
                }
            }
            self.note(
                Note::new(
                    "source.opaque_retained",
                    Stage::Check,
                    "source bytes are retained without interpretation",
                )
                .with_object(rec.id.clone())
                .with_path(path.clone()),
            );
        }
        for link in &rec.links {
            let ok = match doc.boards.get(&link.board) {
                Some(b) => self.exists(b, &link.object),
                None => false,
            };
            if !ok {
                self.err(
                    "fidelity.link",
                    &path,
                    "link names no existing board object",
                );
            }
        }
    }

    // ----- board -----
    fn board(&mut self, doc: &Document, path: &str, b: &Board) {
        self.point(&j(&j(path, "frame"), "origin"), &b.frame.origin);
        if let Some(t) = &b.frame.source_transform {
            self.transform(&j(&j(path, "frame"), "source_transform"), t);
        }
        for (i, r) in b.boundary.iter().enumerate() {
            self.region(&ji(&j(path, "boundary"), i), r);
        }
        self.layers(path, b);
        self.appearance(path, b);
        self.drill_ids.clear();
        self.backdrill_refs.clear();
        self.nets(path, b);
        for (id, nc) in &b.netclasses {
            let p = j(&j(path, "netclasses"), id);
            self.id(&p, id);
            for (name, v) in [
                ("clearance", nc.clearance),
                ("track_width", nc.track_width),
                ("via_diameter", nc.via_diameter),
                ("via_drill", nc.via_drill),
                ("diff_pair_gap", nc.diff_pair_gap),
                ("diff_pair_width", nc.diff_pair_width),
            ] {
                self.opt_nonneg(&j(&p, name), v);
            }
        }
        self.differential_pairs(path, b);
        self.rules(path, b);
        for (id, fp) in &b.footprints {
            self.footprint(doc, path, b, id, fp);
        }
        self.components(doc, path, b);
        self.variants(doc, path, b);
        for (id, r) in &b.routes {
            self.route(path, b, id, r);
        }
        for (id, via) in &b.vias {
            self.via(path, b, id, via);
        }
        for (id, z) in &b.zones {
            self.zone(path, b, id, z);
        }
        for (id, c) in &b.copper_regions {
            let p = j(&j(path, "copper_regions"), id);
            self.id(&p, id);
            self.layer_ref(&j(&p, "layer"), b, &c.layer, Some(LayerKind::Copper));
            self.net_ref(&j(&p, "net"), b, &c.net);
            if let Some(o) = &c.owner {
                self.object_ref(&j(&p, "owner"), b, o);
            }
            if c.regions.is_empty() {
                self.err(
                    "path.empty",
                    &j(&p, "regions"),
                    "copper region has no boundary",
                );
            }
            for (i, r) in c.regions.iter().enumerate() {
                self.region(&ji(&j(&p, "regions"), i), r);
            }
        }
        for (id, k) in &b.keepouts {
            self.keepout(&j(&j(path, "keepouts"), id), b, id, k);
        }
        for (i, d) in b.drills.iter().enumerate() {
            self.drill(&ji(&j(path, "drills"), i), b, d);
        }
        for (id, t) in &b.texts {
            self.text(&j(&j(path, "texts"), id), doc, b, id, t);
        }
        for (id, g) in &b.graphics {
            self.graphic(&j(&j(path, "graphics"), id), b, id, g, true);
        }
        self.annotations(path, b);
        for (id, body) in &b.bodies {
            let p = j(&j(path, "bodies"), id);
            self.id(&p, id);
            self.body(doc, &p, body);
        }
        self.groups(path, b);
        // Back-drill bores resolve against every drill of the board.
        let refs = std::mem::take(&mut self.backdrill_refs);
        for (p, own, bore) in refs {
            if !self.drill_ids.contains(&bore) {
                self.err(
                    "ref.missing",
                    &p,
                    "back-drill bore names no drill operation",
                );
            } else if bore == own {
                self.err("drill.invalid", &p, "a back-drill cannot refer to itself");
            }
        }
    }

    fn layer_ref(&mut self, path: &str, b: &Board, id: &str, kind: Option<LayerKind>) {
        match b.layers.get(id) {
            None => self.err("ref.missing", path, format!("layer {id:?} does not exist")),
            Some(l) => {
                if let Some(k) = kind {
                    if l.kind != k {
                        self.err(
                            "layer.kind_mismatch",
                            path,
                            format!("layer {id:?} must be of kind {k:?}"),
                        );
                    }
                }
            }
        }
    }

    fn net_ref(&mut self, path: &str, b: &Board, n: &NetRef) {
        if let NetRef::Net { id } = n {
            if !b.nets.contains_key(id) {
                self.err("ref.missing", path, format!("net {id:?} does not exist"));
            }
        }
    }

    /// Whether a board has the object a reference names. Finding a drill scans the drill list,
    /// so that scan is metered.
    fn exists(&mut self, b: &Board, r: &ObjectRef) -> bool {
        if r.kind == ObjectKind::Drill && !self.spend(b.drills.len() as u64) {
            return true;
        }
        object_exists(b, r)
    }

    fn object_ref(&mut self, path: &str, b: &Board, r: &ObjectRef) {
        if !self.exists(b, r) {
            self.err(
                "ref.missing",
                path,
                format!("{:?} {:?} does not exist", r.kind, r.id),
            );
        }
    }

    fn layers(&mut self, path: &str, b: &Board) {
        for (id, l) in &b.layers {
            let p = j(&j(path, "layers"), id);
            self.id(&p, id);
            if let Some(pair) = &l.paired_layer {
                match b.layers.get(pair) {
                    None => self.err(
                        "ref.missing",
                        &j(&p, "paired_layer"),
                        "paired layer does not exist",
                    ),
                    Some(other) => {
                        if other.paired_layer.as_deref() != Some(id.as_str()) {
                            self.err(
                                "layer.pair",
                                &j(&p, "paired_layer"),
                                "pairing is not mutual",
                            );
                        }
                        if pair == id {
                            self.err(
                                "layer.pair",
                                &j(&p, "paired_layer"),
                                "a layer cannot pair with itself",
                            );
                        }
                    }
                }
            }
            if (l.copper_type.is_some() || l.polarity.is_some()) && l.kind != LayerKind::Copper {
                self.err(
                    "layer.kind_mismatch",
                    &p,
                    "copper type and polarity belong to copper layers",
                );
            }
            if l.kind == LayerKind::Unclassified
                || l.mapping_origin == Some(MappingOrigin::Unmapped)
            {
                self.note(
                    Note::new(
                        "layer.unmapped",
                        Stage::Check,
                        "layer identity is retained but its role is unresolved",
                    )
                    .with_object(id.clone())
                    .with_path(p.clone()),
                );
            }
        }
        if let Some(s) = &b.stackup {
            self.stackup(path, b, s);
        }
    }

    fn stack_index(b: &Board, layer: &str) -> Option<usize> {
        b.stackup
            .as_ref()?
            .strata
            .iter()
            .position(|s| s.layer.as_deref() == Some(layer))
    }

    fn stackup(&mut self, path: &str, b: &Board, s: &Stackup) {
        let sp = j(path, "stackup");
        self.opt_pos(&j(&sp, "nominal_thickness"), s.nominal_thickness);
        let mut ids = BTreeSet::new();
        let mut prev_bottom: Option<f64> = None;
        let mut sum = 0.0;
        let mut all_thick = true;
        for (i, st) in s.strata.iter().enumerate() {
            let p = ji(&j(&sp, "strata"), i);
            self.id(&j(&p, "id"), &st.id);
            if !ids.insert(st.id.as_str()) {
                self.err("id.duplicate", &j(&p, "id"), "duplicate stratum ID");
            }
            if let Some(l) = &st.layer {
                self.layer_ref(&j(&p, "layer"), b, l, None);
            }
            self.opt_pos(&j(&p, "thickness"), st.thickness);
            for (n, v) in [("z_top", st.z_top), ("z_bottom", st.z_bottom)] {
                if let Some(v) = v {
                    self.coord(&j(&p, n), v);
                }
            }
            if let (Some(t), Some(bm)) = (st.z_top, st.z_bottom) {
                if t <= bm {
                    self.err("stack.order", &p, "z_top must be above z_bottom");
                }
                if let Some(th) = st.thickness {
                    if (t - bm - th).abs() > self.tol {
                        self.err("stack.order", &p, "thickness disagrees with z bounds");
                    }
                }
            }
            if let (Some(pb), Some(t)) = (prev_bottom, st.z_top) {
                if t > pb + self.tol {
                    self.err("stack.order", &p, "stratum overlaps the one above it");
                }
            }
            if st.z_bottom.is_some() {
                prev_bottom = st.z_bottom;
            }
            match st.thickness {
                Some(t) if t.is_finite() => sum += t,
                _ => all_thick = false,
            }
            if let Some(e) = st.dielectric_constant {
                if self.fin(&j(&p, "dielectric_constant"), e) && e < 1.0 {
                    self.err(
                        "number.out_of_range",
                        &j(&p, "dielectric_constant"),
                        "dielectric constant is at least 1",
                    );
                }
            }
            self.opt_nonneg(&j(&p, "loss_tangent"), st.loss_tangent);
            self.opt_pos(&j(&p, "copper_weight_oz"), st.copper_weight_oz);
        }
        if let (Some(nominal), true, false) = (s.nominal_thickness, all_thick, s.strata.is_empty())
        {
            if nominal.is_finite()
                && (nominal - sum).abs() > self.tol.max(1e-9) * s.strata.len() as f64
            {
                self.err(
                    "stack.thickness_mismatch",
                    &j(&sp, "nominal_thickness"),
                    "nominal thickness and summed strata disagree",
                );
            }
        }
    }

    fn appearance(&mut self, path: &str, b: &Board) {
        let ap = j(path, "appearance");
        let mut colors: Vec<(String, &Color)> = Vec::new();
        for (side, c) in &b.appearance.solder_mask {
            colors.push((
                j(&j(&ap, "solder_mask"), &format!("{side:?}").to_lowercase()),
                c,
            ));
        }
        for (side, c) in &b.appearance.silkscreen {
            colors.push((
                j(&j(&ap, "silkscreen"), &format!("{side:?}").to_lowercase()),
                c,
            ));
        }
        if let Some(c) = &b.appearance.surface_finish {
            colors.push((j(&ap, "surface_finish"), c));
        }
        if let Some(c) = &b.appearance.board_edge {
            colors.push((j(&ap, "board_edge"), c));
        }
        for (p, c) in colors {
            self.color(&p, c);
        }
    }

    fn color(&mut self, path: &str, c: &Color) {
        if let Some(rgba) = c.rgba {
            for (i, v) in rgba.iter().enumerate() {
                self.unit_range(&ji(&j(path, "rgba"), i), *v);
            }
        }
    }

    // ----- geometry -----
    fn curve(&mut self, path: &str, c: &Curve) {
        if !self.spend(1) {
            return;
        }
        match c {
            Curve::Line { start, end } => {
                self.point(&j(path, "start"), start);
                self.point(&j(path, "end"), end);
                if start == end {
                    self.err("curve.invalid", path, "a line has zero length");
                }
            }
            Curve::Circle { center, radius } => {
                self.point(&j(path, "center"), center);
                self.pos(&j(path, "radius"), *radius);
            }
            Curve::Arc {
                center,
                radius,
                start_angle,
                sweep,
            } => {
                self.point(&j(path, "center"), center);
                self.pos(&j(path, "radius"), *radius);
                self.fin(&j(path, "start_angle"), *start_angle);
                self.sweep(&j(path, "sweep"), *sweep);
            }
            Curve::Ellipse {
                center,
                rx,
                ry,
                rotation,
            } => {
                self.point(&j(path, "center"), center);
                self.pos(&j(path, "rx"), *rx);
                self.pos(&j(path, "ry"), *ry);
                self.fin(&j(path, "rotation"), *rotation);
            }
            Curve::EllipticalArc {
                center,
                rx,
                ry,
                rotation,
                start_angle,
                sweep,
            } => {
                self.point(&j(path, "center"), center);
                self.pos(&j(path, "rx"), *rx);
                self.pos(&j(path, "ry"), *ry);
                self.fin(&j(path, "rotation"), *rotation);
                self.fin(&j(path, "start_angle"), *start_angle);
                self.sweep(&j(path, "sweep"), *sweep);
            }
            Curve::QuadraticBezier { p0, p1, p2 } => {
                for (n, p) in [("p0", p0), ("p1", p1), ("p2", p2)] {
                    self.point(&j(path, n), p);
                }
            }
            Curve::CubicBezier { p0, p1, p2, p3 } => {
                for (n, p) in [("p0", p0), ("p1", p1), ("p2", p2), ("p3", p3)] {
                    self.point(&j(path, n), p);
                }
            }
            Curve::Spline {
                degree,
                control_points,
                weights,
                knots,
                interval,
            } => {
                self.spline(
                    path,
                    *degree,
                    control_points,
                    weights.as_deref(),
                    knots,
                    *interval,
                );
            }
        }
    }

    fn sweep(&mut self, path: &str, sweep: f64) {
        if self.fin(path, sweep) && (sweep == 0.0 || sweep.abs() > 360.0) {
            self.err(
                "curve.sweep",
                path,
                "sweep must be nonzero and within [-360, 360] degrees",
            );
        }
    }

    fn spline(
        &mut self,
        path: &str,
        degree: u32,
        pts: &[Point],
        weights: Option<&[f64]>,
        knots: &[f64],
        interval: Option<[f64; 2]>,
    ) {
        let n = pts.len();
        let p = degree as usize;
        // One evaluation walks the knots and blends the square of the degree.
        let blends = (p.min(MAX_SPLINE_DEGREE) as u64).pow(2);
        let evaluations = CURVE_EVALUATIONS.saturating_mul((n as u64).saturating_add(blends));
        if !self.spend(evaluations.saturating_add(knots.len() as u64)) {
            return;
        }
        let mut ok = true;
        if degree == 0 || p > MAX_SPLINE_DEGREE {
            self.err(
                "spline.invalid",
                &j(path, "degree"),
                format!("degree must be within 1 to {MAX_SPLINE_DEGREE}"),
            );
            ok = false;
        }
        if n <= p {
            self.err(
                "spline.invalid",
                &j(path, "control_points"),
                "a spline needs more control points than its degree",
            );
            ok = false;
        }
        for (i, pt) in pts.iter().enumerate() {
            self.point(&ji(&j(path, "control_points"), i), pt);
        }
        if let Some(w) = weights {
            if w.len() != n {
                self.err(
                    "spline.invalid",
                    &j(path, "weights"),
                    "one weight per control point",
                );
                ok = false;
            }
            for (i, v) in w.iter().enumerate() {
                if !(v.is_finite() && *v > 0.0) {
                    self.err(
                        "spline.invalid",
                        &ji(&j(path, "weights"), i),
                        "weights must be finite and positive",
                    );
                    ok = false;
                }
            }
        }
        if n.checked_add(p).and_then(|v| v.checked_add(1)) != Some(knots.len()) {
            self.err(
                "spline.invalid",
                &j(path, "knots"),
                "knot count must be control points plus degree plus one",
            );
            ok = false;
        }
        if knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w.first() > w.get(1)) {
            self.err(
                "spline.invalid",
                &j(path, "knots"),
                "knots must be finite and nondecreasing",
            );
            ok = false;
        }
        if ok {
            let (lo, hi) = (
                knots.get(p).copied().unwrap_or(0.0),
                knots.get(n).copied().unwrap_or(0.0),
            );
            if hi <= lo {
                self.err(
                    "spline.invalid",
                    &j(path, "knots"),
                    "the parameter domain is empty",
                );
            } else if let Some([a, b]) = interval {
                if !(a.is_finite() && b.is_finite()) {
                    self.err(
                        "number.not_finite",
                        &j(path, "interval"),
                        "interval is not finite",
                    );
                } else if a >= b || a < lo - 1e-12 || b > hi + 1e-12 {
                    self.err(
                        "curve.interval",
                        &j(path, "interval"),
                        "interval must be increasing and within the knot domain",
                    );
                }
            }
        }
    }

    fn curve_use(&mut self, path: &str, u: &CurveUse) {
        self.curve(&j(path, "curve"), &u.curve);
        let Some((lo, hi)) = u.curve.domain() else {
            return;
        };
        if let Some([a, b]) = u.interval {
            if !(a.is_finite() && b.is_finite()) {
                self.err(
                    "number.not_finite",
                    &j(path, "interval"),
                    "interval is not finite",
                );
            } else if a >= b || a < lo - 1e-12 || b > hi + 1e-12 {
                self.err(
                    "curve.interval",
                    &j(path, "interval"),
                    "interval must be increasing and within the curve domain",
                );
            }
        }
    }

    fn path_(&mut self, path: &str, uses: &[CurveUse], closure: Closure) {
        if uses.is_empty() {
            self.err("path.empty", path, "path has no curves");
            return;
        }
        for (i, u) in uses.iter().enumerate() {
            // A sound whole curve needs no path. It costs the same work as the full check.
            if u.interval.is_none() && plainly_sound(&u.curve) {
                self.spend(1);
            } else {
                self.curve_use(&ji(path, i), u);
            }
        }
        if self.exceeded.is_some() {
            return;
        }
        let ends: Vec<Option<(Point, Point)>> = uses.iter().map(CurveUse::endpoints).collect();
        let check =
            |a: Option<(Point, Point)>, b: Option<(Point, Point)>, at: usize, v: &mut V<'_>| {
                if let (Some((_, e)), Some((s, _))) = (a, b) {
                    if e.distance(s) > v.tol {
                        v.err(
                            "path.not_continuous",
                            &ji(path, at),
                            "curves do not meet within the tolerance",
                        );
                    }
                }
            };
        for (i, pair) in ends.windows(2).enumerate() {
            if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                check(*a, *b, i + 1, self);
            }
        }
        if matches!(closure, Closure::Closed) {
            if let (Some(last), Some(first)) = (ends.last(), ends.first()) {
                check(*last, *first, 0, self);
            }
        }
    }

    fn contour_points(&mut self, uses: &[CurveUse]) -> Vec<Point> {
        if !self.spend((uses.len() as u64).saturating_mul(24)) {
            return Vec::new();
        }
        sample_path(uses, 24)
    }

    /// Points along a contour whose circular arcs stray from it by no more than the tolerance, up to
    /// [`MAX_ARC_POINTS`]. `None` once the budget is spent.
    fn fine_points(&mut self, uses: &[CurveUse]) -> Option<Vec<Point>> {
        let mut out: Vec<Point> = Vec::new();
        for used in uses {
            let (radius, sweep) = match used.curve {
                Curve::Circle { radius, .. } => (radius, 360.0),
                Curve::Arc { radius, sweep, .. } => (radius, sweep.abs()),
                _ => (0.0, 0.0),
            };
            // The turn of a chord whose middle is the tolerance away from the arc.
            let step = 2.0 * (1.0 - (self.tol / radius).clamp(0.0, 1.0)).acos();
            let count = (sweep.to_radians() / step).ceil();
            // A conversion from a float saturates, and gives 0 for what is not a number.
            let count = (count as usize).clamp(24, MAX_ARC_POINTS);
            if !self.spend(count as u64) {
                return None;
            }
            let skip = usize::from(!out.is_empty());
            out.extend(used.sample(count).into_iter().skip(skip));
        }
        Some(out)
    }

    fn region(&mut self, path: &str, r: &Region) {
        self.path_(&j(path, "outer"), &r.outer, Closure::Closed);
        let outer = self.contour_points(&r.outer);
        let mut hole_points = Vec::new();
        for (i, h) in r.holes.iter().enumerate() {
            let hp = ji(&j(path, "holes"), i);
            self.path_(&hp, h, Closure::Closed);
            hole_points.push((hp, self.contour_points(h)));
        }
        if self.exceeded.is_some() {
            return;
        }
        if r.fill_rule.is_none() {
            let area = signed_area(&outer);
            // Huge radii overflow to an area that is not a number; that is no winding either.
            if !outer.is_empty() && (area.is_nan() || area <= 0.0) {
                self.err(
                    "region.winding",
                    &j(path, "outer"),
                    "outer contour must be counterclockwise with area",
                );
            }
            for (hp, pts) in &hole_points {
                let area = signed_area(pts);
                if !pts.is_empty() && (area.is_nan() || area >= 0.0) {
                    self.err(
                        "region.winding",
                        hp,
                        "hole contour must be clockwise with area",
                    );
                }
            }
            let mut all: Vec<(&str, &Vec<Point>)> = vec![(path, &outer)];
            all.extend(hole_points.iter().map(|(p, v)| (p.as_str(), v)));
            for (p, pts) in all {
                let tolerance = self.tol;
                let test = |meter: &mut WorkMeter| contour_crosses_itself(pts, tolerance, meter);
                let Some(crosses) = self.answer(test) else {
                    return;
                };
                if crosses {
                    self.err(
                        "region.self_intersecting",
                        p,
                        "contour crosses itself and no fill rule is given",
                    );
                }
            }
        }
        if outer.is_empty() || hole_points.is_empty() {
            return;
        }
        let around = Inside::new(&outer);
        let mut outside = Vec::new();
        for (hp, pts) in &hole_points {
            if pts.is_empty() {
                continue;
            }
            let Some(reaches) = self.answer(|meter| around.reached_by(pts, meter)) else {
                return;
            };
            if !reaches {
                outside.push((hp, pts));
            }
        }
        if outside.is_empty() {
            return;
        }
        // The chords of an arc run inside it, so a small hole near a large round edge can lie between
        // the two. We look again with finer arcs.
        let Some(finer) = self.fine_points(&r.outer) else {
            return;
        };
        let around = Inside::new(&finer);
        for (hp, pts) in outside {
            let Some(reaches) = self.answer(|meter| around.reached_by(pts, meter)) else {
                return;
            };
            if !reaches {
                self.err(
                    "region.hole_outside",
                    hp,
                    "no part of the hole contour is inside or on the outer contour",
                );
            }
        }
    }

    fn transform(&mut self, path: &str, t: &Transform3) {
        let mut finite = true;
        for (i, v) in t.matrix.iter().enumerate() {
            finite &= self.fin(&ji(&j(path, "matrix"), i), *v);
        }
        if finite && t.determinant().abs() < 1e-12 {
            self.err("transform.singular", path, "transform cannot be inverted");
        }
    }

    // ----- padstacks and drills -----
    fn shape(&mut self, path: &str, s: &Shape) {
        match s {
            Shape::Circle { diameter } => self.pos(&j(path, "diameter"), *diameter),
            Shape::Oval { width, height } | Shape::Rectangle { width, height } => {
                self.pos(&j(path, "width"), *width);
                self.pos(&j(path, "height"), *height);
            }
            Shape::RoundedRectangle {
                width,
                height,
                corner_radius,
                corner_radius_ratio,
                ..
            } => {
                self.pos(&j(path, "width"), *width);
                self.pos(&j(path, "height"), *height);
                self.opt_nonneg(&j(path, "corner_radius"), *corner_radius);
                if let Some(r) = corner_radius {
                    if r.is_finite() && *r > width.min(*height) / 2.0 {
                        self.err(
                            "number.out_of_range",
                            &j(path, "corner_radius"),
                            "radius exceeds half the shorter side",
                        );
                    }
                }
                if let Some(r) = corner_radius_ratio {
                    if self.fin(&j(path, "corner_radius_ratio"), *r) && !(0.0..=0.5).contains(r) {
                        self.err(
                            "number.out_of_range",
                            &j(path, "corner_radius_ratio"),
                            "ratio must be within [0, 0.5]",
                        );
                    }
                }
            }
            Shape::ChamferedRectangle {
                width,
                height,
                chamfer,
                ..
            } => {
                self.pos(&j(path, "width"), *width);
                self.pos(&j(path, "height"), *height);
                self.pos(&j(path, "chamfer"), *chamfer);
                if chamfer.is_finite() && *chamfer >= width.min(*height) {
                    self.err(
                        "number.out_of_range",
                        &j(path, "chamfer"),
                        "chamfer must be smaller than the shorter side",
                    );
                }
            }
            Shape::Trapezoid {
                width,
                top_width,
                height,
            } => {
                self.pos(&j(path, "width"), *width);
                self.pos(&j(path, "top_width"), *top_width);
                self.pos(&j(path, "height"), *height);
            }
            Shape::Polygon { points } => {
                if points.len() < 3 {
                    self.err(
                        "shape.invalid",
                        &j(path, "points"),
                        "a polygon needs at least three points",
                    );
                }
                for (i, p) in points.iter().enumerate() {
                    self.point(&ji(&j(path, "points"), i), p);
                }
                if let Some(crosses) = self.answer(|meter| crossing_place(points, meter)) {
                    if points.len() >= 3 && signed_area(points) <= 0.0 {
                        self.err(
                            "region.winding",
                            &j(path, "points"),
                            "polygon must be counterclockwise with area",
                        );
                    }
                    if crosses.is_some() {
                        self.err(
                            "region.self_intersecting",
                            &j(path, "points"),
                            "polygon crosses itself",
                        );
                    }
                }
            }
            Shape::Custom { operations } => {
                if operations.first().map(|o| o.op) != Some(ShapeOp::Union) {
                    self.err(
                        "shape.invalid",
                        &j(path, "operations"),
                        "a custom shape starts with a union",
                    );
                }
                for (i, o) in operations.iter().enumerate() {
                    self.region(&j(&ji(&j(path, "operations"), i), "region"), &o.region);
                }
            }
        }
    }

    fn padstack(&mut self, path: &str, b: &Board, ps: &Padstack) {
        if ps.layers.is_empty() {
            self.err(
                "padstack.empty",
                &j(path, "layers"),
                "a padstack must state at least one layer",
            );
        }
        for (id, ls) in &ps.layers {
            let p = j(&j(path, "layers"), id);
            self.layer_ref(&p, b, id, None);
            if let LayerShape::Shape {
                shape,
                offset,
                rotation,
            } = ls
            {
                self.shape(&j(&p, "shape"), shape);
                self.point(&j(&p, "offset"), offset);
                self.fin(&j(&p, "rotation"), *rotation);
            }
        }
        for (id, t) in &ps.thermal {
            let p = j(&j(path, "thermal"), id);
            self.layer_ref(&p, b, id, Some(LayerKind::Copper));
            self.opt_pos(&j(&p, "spoke_width"), t.spoke_width);
            self.opt_nonneg(&j(&p, "gap"), t.gap);
            if let Some(a) = t.spoke_angle {
                self.fin(&j(&p, "spoke_angle"), a);
            }
            if t.spoke_count == Some(0) {
                self.err(
                    "number.out_of_range",
                    &j(&p, "spoke_count"),
                    "spoke count must be at least 1",
                );
            }
        }
        self.opt_nonneg(&j(path, "clearance"), ps.clearance);
        for (id, m) in &ps.margins {
            let p = j(&j(path, "margins"), id);
            match b.layers.get(id) {
                None => self.err("ref.missing", &p, format!("layer {id:?} does not exist")),
                Some(l) if !matches!(l.kind, LayerKind::SolderMask | LayerKind::Paste) => {
                    self.err(
                        "layer.kind_mismatch",
                        &p,
                        "margins belong to mask or paste layers",
                    );
                }
                Some(_) => {}
            }
            if let Some(a) = m.absolute {
                self.fin(&j(&p, "absolute"), a);
            }
            if let Some(r) = m.ratio {
                self.fin(&j(&p, "ratio"), r);
            }
        }
        for id in ps.tenting.keys() {
            let p = j(&j(path, "tenting"), id);
            self.layer_ref(&p, b, id, Some(LayerKind::SolderMask));
        }
    }

    fn drill(&mut self, path: &str, b: &Board, d: &Drill) {
        self.id(&j(path, "id"), &d.id);
        if !self.drill_ids.insert(d.id.clone()) {
            self.err("id.duplicate", &j(path, "id"), "duplicate drill ID");
        }
        let pp = j(path, "profile");
        match &d.profile {
            DrillProfile::Round { diameter } => self.pos(&j(&pp, "diameter"), *diameter),
            DrillProfile::Slot {
                width,
                length,
                rotation,
            } => {
                self.pos(&j(&pp, "width"), *width);
                self.pos(&j(&pp, "length"), *length);
                self.fin(&j(&pp, "rotation"), *rotation);
                if width.is_finite() && length.is_finite() && length < width {
                    self.err("drill.invalid", &pp, "slot length is less than its width");
                }
            }
            DrillProfile::Square { size, rotation } => {
                self.pos(&j(&pp, "size"), *size);
                self.fin(&j(&pp, "rotation"), *rotation);
            }
            DrillProfile::Custom { region } => self.region(&j(&pp, "region"), region),
        }
        self.point(&j(path, "offset"), &d.offset);
        self.opt_pos(&j(path, "plating_thickness"), d.plating_thickness);
        if d.plating_thickness.is_some() && d.plating != Plating::Plated {
            self.err(
                "drill.invalid",
                &j(path, "plating_thickness"),
                "only a plated hole has a plating thickness",
            );
        }
        let sp = j(path, "span");
        match &d.span {
            DrillSpan::Through | DrillSpan::Unknown => {}
            DrillSpan::Layers { start, end } => {
                self.layer_ref(&j(&sp, "start"), b, start, None);
                self.layer_ref(&j(&sp, "end"), b, end, None);
                self.span_order(&sp, b, start, end);
            }
            DrillSpan::Depth { start, depth } => {
                self.layer_ref(&j(&sp, "start"), b, start, None);
                self.pos(&j(&sp, "depth"), *depth);
            }
        }
        if let Some(bd) = &d.backdrill {
            let bp = j(path, "backdrill");
            self.backdrill_refs
                .push((j(&bp, "bore"), d.id.clone(), bd.bore.clone()));
            self.pos(&j(&bp, "tool_diameter"), bd.tool_diameter);
            self.opt_nonneg(&j(&bp, "max_stub"), bd.max_stub);
            match &bd.stop {
                BackdrillStop::Layer { layer } => {
                    self.layer_ref(&j(&j(&bp, "stop"), "layer"), b, layer, None)
                }
                BackdrillStop::Depth { depth } => self.pos(&j(&j(&bp, "stop"), "depth"), *depth),
            }
            if !matches!(bd.entry_side, Side::Top | Side::Bottom) {
                self.err(
                    "drill.invalid",
                    &j(&bp, "entry_side"),
                    "a back-drill enters from the top or the bottom",
                );
            }
        }
    }

    fn span_order(&mut self, path: &str, b: &Board, start: &str, end: &str) {
        let strata = b.stackup.as_ref().map_or(0, |s| s.strata.len() as u64);
        if !self.spend(strata.saturating_mul(2)) {
            return;
        }
        if let (Some(s), Some(e)) = (Self::stack_index(b, start), Self::stack_index(b, end)) {
            if s > e {
                self.err(
                    "stack.span",
                    path,
                    "span start is below its end in the stack",
                );
            }
        }
    }

    // ----- nets and rules -----
    fn nets(&mut self, path: &str, b: &Board) {
        for (id, n) in &b.nets {
            let p = j(&j(path, "nets"), id);
            self.id(&p, id);
            for pin in &n.pins {
                let pp = j(&p, "pins");
                match b.components.get(&pin.component) {
                    None => self.err("ref.missing", &pp, "pin names a missing component"),
                    Some(c) => {
                        if !b
                            .footprints
                            .get(&c.footprint)
                            .is_some_and(|f| f.pads.contains_key(&pin.pad))
                        {
                            self.err(
                                "ref.missing",
                                &pp,
                                "pin names a pad its footprint does not have",
                            );
                        }
                        if let Some(NetRef::Net { id: other }) = c.pad_nets.get(&pin.pad) {
                            if other != id {
                                self.err(
                                    "net.membership",
                                    &pp,
                                    "the component places this pad on another net",
                                );
                            }
                        } else if let Some(other) = c.pad_nets.get(&pin.pad) {
                            if *other != NetRef::Unknown {
                                self.err(
                                    "net.membership",
                                    &pp,
                                    "the component places this pad on no net",
                                );
                            }
                        }
                    }
                }
            }
            for t in &n.ties {
                if !b.nets.contains_key(t) {
                    self.err("ref.missing", &j(&p, "ties"), "tied net does not exist");
                } else if t == id {
                    self.err("ref.cycle", &j(&p, "ties"), "a net cannot tie to itself");
                }
            }
            for c in &n.classes {
                if !b.netclasses.contains_key(c) {
                    self.err("ref.missing", &j(&p, "classes"), "netclass does not exist");
                }
            }
        }
    }

    fn differential_pairs(&mut self, path: &str, b: &Board) {
        for (id, pair) in &b.differential_pairs {
            let p = j(&j(path, "differential_pairs"), id);
            self.id(&p, id);
            for (side, net) in [("positive", &pair.positive), ("negative", &pair.negative)] {
                if !b.nets.contains_key(net) {
                    self.err("ref.missing", &j(&p, side), "paired net does not exist");
                }
            }
            if pair.positive == pair.negative {
                self.err(
                    "id.duplicate",
                    &j(&p, "negative"),
                    "a differential pair needs two different nets",
                );
            }
        }
    }

    fn rules(&mut self, path: &str, b: &Board) {
        for (id, r) in &b.rules {
            let p = j(&j(path, "rules"), id);
            self.id(&p, id);
            if r.scope.is_empty() {
                self.err(
                    "rule.selector",
                    &j(&p, "scope"),
                    "a rule needs at least one selector",
                );
            }
            for s in &r.scope {
                let ok = match s {
                    Selector::All => true,
                    Selector::Net { id } => b.nets.contains_key(id),
                    Selector::NetClass { id } => b.netclasses.contains_key(id),
                    Selector::Layer { id } => b.layers.contains_key(id),
                    Selector::Component { id } => b.components.contains_key(id),
                };
                if !ok {
                    self.err(
                        "rule.selector",
                        &j(&p, "scope"),
                        "selector names no existing object",
                    );
                }
            }
            let cp = j(&p, "constraint");
            let range = |v: &mut V<'_>, name: &str, lo: Option<f64>, hi: Option<f64>| {
                v.opt_nonneg(&j(&cp, name), lo);
                v.opt_nonneg(&j(&cp, name), hi);
                if let (Some(a), Some(c)) = (lo, hi) {
                    if a > c {
                        v.err("number.out_of_range", &cp, "minimum exceeds maximum");
                    }
                }
            };
            match &r.constraint {
                Constraint::Clearance { min } | Constraint::EdgeClearance { min } => {
                    self.nonneg(&j(&cp, "min"), *min);
                }
                Constraint::TrackWidth {
                    min,
                    preferred,
                    max,
                } => {
                    range(self, "min", *min, *max);
                    self.opt_nonneg(&j(&cp, "preferred"), *preferred);
                }
                Constraint::Via { diameter, drill } => {
                    self.opt_pos(&j(&cp, "diameter"), *diameter);
                    self.opt_pos(&j(&cp, "drill"), *drill);
                }
                Constraint::DifferentialPair {
                    gap,
                    width,
                    max_length,
                    max_skew,
                } => {
                    self.opt_nonneg(&j(&cp, "gap"), *gap);
                    self.opt_pos(&j(&cp, "width"), *width);
                    self.opt_nonneg(&j(&cp, "max_length"), *max_length);
                    self.opt_nonneg(&j(&cp, "max_skew"), *max_skew);
                }
                Constraint::Length { min, max } | Constraint::HoleSize { min, max } => {
                    range(self, "min", *min, *max);
                }
                Constraint::Opaque { .. } if r.constraint.as_board_minimum().is_some() => {}
                Constraint::Opaque { .. } => self.note(
                    Note::new(
                        "rule.opaque_retained",
                        Stage::Check,
                        "rule expression is retained without executable semantics",
                    )
                    .with_object(id.clone())
                    .with_path(p.clone()),
                ),
            }
        }
    }

    // ----- footprints, components, variants -----
    fn footprint(&mut self, doc: &Document, path: &str, b: &Board, id: &str, fp: &Footprint) {
        let p = j(&j(path, "footprints"), id);
        self.id(&p, id);
        for (pid, pad) in &fp.pads {
            let pp = j(&j(&p, "pads"), pid);
            self.id(&pp, pid);
            self.point(&j(&pp, "position"), &pad.position);
            self.fin(&j(&pp, "rotation"), pad.rotation);
            self.padstack(&j(&pp, "padstack"), b, &pad.padstack);
            // Drill IDs are unique per board; footprint pads are shared by their components.
            for (i, d) in pad.drills.iter().enumerate() {
                self.drill(&ji(&j(&pp, "drills"), i), b, d);
            }
        }
        for (gid, g) in &fp.graphics {
            self.graphic(&j(&j(&p, "graphics"), gid), b, gid, g, false);
        }
        for (tid, t) in &fp.texts {
            self.text(&j(&j(&p, "texts"), tid), doc, b, tid, t);
        }
        for (kid, k) in &fp.rule_areas {
            self.keepout(&j(&j(&p, "rule_areas"), kid), b, kid, k);
        }
        for (i, a) in fp.anchors.iter().enumerate() {
            self.point(&j(&ji(&j(&p, "anchors"), i), "position"), &a.position);
        }
    }

    fn components(&mut self, doc: &Document, path: &str, b: &Board) {
        let mut designators: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (id, c) in &b.components {
            let p = j(&j(path, "components"), id);
            self.id(&p, id);
            designators
                .entry(c.designator.as_str())
                .or_default()
                .push(id.as_str());
            let fp = b.footprints.get(&c.footprint);
            if fp.is_none() {
                self.err(
                    "ref.missing",
                    &j(&p, "footprint"),
                    "footprint does not exist",
                );
            }
            self.placement(&j(&p, "placement"), &c.placement);
            if let Some(s) = &c.schematic {
                self.id(&j(&j(&p, "schematic"), "id"), &s.id);
            }
            for (pad, net) in &c.pad_nets {
                let pp = j(&j(&p, "pad_nets"), pad);
                if fp.is_some_and(|f| !f.pads.contains_key(pad)) {
                    self.err("ref.missing", &pp, "pad does not exist in the footprint");
                }
                self.net_ref(&pp, b, net);
            }
            match c.body_mode {
                BodyMode::Shown if c.models.is_empty() => {
                    self.err(
                        "component.body_mode",
                        &j(&p, "models"),
                        "a shown body needs at least one model instance",
                    );
                }
                BodyMode::Hidden | BodyMode::Unknown if !c.models.is_empty() => {
                    self.err(
                        "component.body_mode",
                        &j(&p, "models"),
                        "model instances need the body mode shown",
                    );
                }
                _ => {}
            }
            for (i, m) in c.models.iter().enumerate() {
                self.model(doc, &ji(&j(&p, "models"), i), m);
            }
        }
        for (name, ids) in designators {
            if !name.is_empty() && ids.len() > 1 {
                for id in ids {
                    self.err(
                        "designator.duplicate",
                        &j(&j(&j(path, "components"), id), "designator"),
                        format!("designator {name:?} is used twice"),
                    );
                }
            }
        }
    }

    fn placement(&mut self, path: &str, pl: &Placement) {
        self.point(&j(path, "position"), &pl.position);
        self.coord(&j(path, "z"), pl.z);
        self.fin(&j(path, "rotation"), pl.rotation);
        if let Some(t) = &pl.transform {
            self.transform(&j(path, "transform"), t);
            let want = pl.derived_transform();
            let tol = self.tol.max(1e-9);
            let finite = pl.position.x.is_finite()
                && pl.position.y.is_finite()
                && pl.z.is_finite()
                && pl.rotation.is_finite();
            if finite
                && t.matrix
                    .iter()
                    .zip(want.matrix.iter())
                    .any(|(a, b)| a.is_finite() && (a - b).abs() > tol)
            {
                self.err(
                    "transform.inconsistent",
                    &j(path, "transform"),
                    "the stored transform contradicts position, rotation, side, and mirror",
                );
            }
        }
    }

    fn model(&mut self, doc: &Document, path: &str, m: &ModelInstance) {
        if !doc.resources.contains_key(&m.resource) {
            self.err(
                "ref.missing",
                &j(path, "resource"),
                "model resource does not exist",
            );
        }
        self.transform(&j(path, "transform"), &m.transform);
        self.opt_pos(&j(path, "unit_scale"), m.unit_scale);
        if let Some(c) = &m.appearance {
            self.color(&j(path, "appearance"), c);
        }
    }

    fn variants(&mut self, doc: &Document, path: &str, b: &Board) {
        for (id, v) in &b.variants {
            let p = j(&j(path, "variants"), id);
            self.id(&p, id);
            for (cid, o) in &v.overrides {
                let op = j(&j(&p, "overrides"), cid);
                if !b.components.contains_key(cid) {
                    self.err("ref.missing", &op, "variant overrides a missing component");
                }
                if let Some(f) = &o.footprint {
                    if !b.footprints.contains_key(f) {
                        self.err(
                            "ref.missing",
                            &j(&op, "footprint"),
                            "replacement footprint does not exist",
                        );
                    }
                }
                for (i, m) in o.models.iter().flatten().enumerate() {
                    self.model(doc, &ji(&j(&op, "models"), i), m);
                }
            }
        }
    }

    fn groups(&mut self, path: &str, b: &Board) {
        for (id, g) in &b.groups {
            let p = j(&j(path, "groups"), id);
            self.id(&p, id);
            for m in &g.members {
                self.object_ref(&j(&p, "members"), b, m);
            }
        }
        // Groups must not contain each other (depth-first search, three colors).
        let mut state: BTreeMap<&str, u8> = BTreeMap::new();
        for start in b.groups.keys() {
            let mut stack: Vec<(&str, Vec<&str>)> = Vec::new();
            if state.contains_key(start.as_str()) {
                continue;
            }
            state.insert(start, 1);
            stack.push((start, children(b, start)));
            while let Some((node, kids)) = stack.last_mut() {
                match kids.pop() {
                    Some(next) => match state.get(next).copied() {
                        Some(1) => {
                            let p = j(&j(&j(path, "groups"), node), "members");
                            self.err("group.cycle", &p, "groups contain each other");
                        }
                        Some(_) => {}
                        None => {
                            state.insert(next, 1);
                            let kids = children(b, next);
                            stack.push((next, kids));
                        }
                    },
                    None => {
                        let done = *node;
                        state.insert(done, 2);
                        stack.pop();
                    }
                }
            }
        }
    }

    // ----- routing -----
    fn route(&mut self, path: &str, b: &Board, id: &str, r: &Route) {
        let p = j(&j(path, "routes"), id);
        self.id(&p, id);
        self.layer_ref(&j(&p, "layer"), b, &r.layer, Some(LayerKind::Copper));
        self.net_ref(&j(&p, "net"), b, &r.net);
        self.path_(&j(&p, "path"), &r.path, Closure::Open);
        if let Some(o) = &r.owner {
            self.object_ref(&j(&p, "owner"), b, o);
        }
        let wp = j(&p, "width");
        match &r.width {
            Width::Fixed { width } => self.pos(&j(&wp, "width"), *width),
            Width::Profile { stations } => {
                if stations.is_empty() {
                    self.err("number.out_of_range", &wp, "a width profile needs stations");
                }
                let mut last = f64::NEG_INFINITY;
                for (i, s) in stations.iter().enumerate() {
                    let sp = ji(&j(&wp, "stations"), i);
                    self.unit_range(&j(&sp, "position"), s.position);
                    self.pos(&j(&sp, "width"), s.width);
                    if s.position < last {
                        self.err(
                            "number.out_of_range",
                            &j(&sp, "position"),
                            "stations must be in order",
                        );
                    }
                    last = s.position;
                }
            }
        }
    }

    fn via(&mut self, path: &str, b: &Board, id: &str, v: &Via) {
        let p = j(&j(path, "vias"), id);
        self.id(&p, id);
        self.net_ref(&j(&p, "net"), b, &v.net);
        self.point(&j(&p, "position"), &v.position);
        self.padstack(&j(&p, "padstack"), b, &v.padstack);
        for (i, d) in v.drills.iter().enumerate() {
            self.drill(&ji(&j(&p, "drills"), i), b, d);
        }
        if let Some(s) = &v.span {
            let sp = j(&p, "span");
            self.layer_ref(&j(&sp, "start"), b, &s.start, None);
            self.layer_ref(&j(&sp, "end"), b, &s.end, None);
            self.span_order(&sp, b, &s.start, &s.end);
        }
        // The one word and the single properties may not contradict each other.
        let denied = v.fill.and_then(|fill| match fill {
            ViaFill::Filled => (v.protection.filled == Some(false)).then_some("filled"),
            ViaFill::Capped => (v.protection.capped == Some(false)).then_some("capped"),
            ViaFill::Plugged => v.protection.plugged.both(false).then_some("plugged"),
        });
        if let Some(property) = denied {
            self.err(
                "via.fill_conflict",
                &j(&j(&p, "protection"), property),
                "the via's fill says yes and its protection says no",
            );
        }
        for s in &v.stack {
            if !b.vias.contains_key(s) {
                self.err("ref.missing", &j(&p, "stack"), "stacked via does not exist");
            } else if s == id {
                self.err("ref.cycle", &j(&p, "stack"), "a via cannot stack on itself");
            }
        }
    }

    fn zone(&mut self, path: &str, b: &Board, id: &str, z: &Zone) {
        let p = j(&j(path, "zones"), id);
        self.id(&p, id);
        self.net_ref(&j(&p, "net"), b, &z.net);
        if z.layers.is_empty() {
            self.err(
                "path.empty",
                &j(&p, "layers"),
                "a zone needs at least one layer",
            );
        }
        for l in &z.layers {
            self.layer_ref(&j(&p, "layers"), b, l, Some(LayerKind::Copper));
        }
        if z.boundary.is_empty() {
            self.err("path.empty", &j(&p, "boundary"), "a zone needs a boundary");
        }
        for (i, r) in z.boundary.iter().enumerate() {
            self.region(&ji(&j(&p, "boundary"), i), r);
        }
        self.opt_nonneg(&j(&p, "clearance"), z.clearance);
        self.opt_pos(&j(&p, "min_width"), z.min_width);
        if let Some(t) = &z.thermal {
            self.opt_pos(&j(&j(&p, "thermal"), "spoke_width"), t.spoke_width);
            self.opt_nonneg(&j(&j(&p, "thermal"), "gap"), t.gap);
        }
        if let Some(h) = &z.hatch {
            let hp = j(&p, "hatch");
            self.pos(&j(&hp, "pitch"), h.pitch);
            self.pos(&j(&hp, "width"), h.width);
            self.fin(&j(&hp, "angle"), h.angle);
        }
        if let Some(i) = &z.island_removal {
            self.opt_nonneg(&j(&j(&p, "island_removal"), "min_area"), i.min_area);
        }
        if let Some(f) = &z.fill {
            let fp = j(&p, "fill");
            if let Some(d) = &f.input_digest {
                self.digest(&j(&fp, "input_digest"), d);
            }
            for (layer, regions) in &f.regions {
                let lp = j(&j(&fp, "regions"), layer);
                if !z.layers.contains(layer) {
                    self.err(
                        "ref.missing",
                        &lp,
                        "the saved fill is on a layer the zone is not on",
                    );
                }
                for (i, r) in regions.iter().enumerate() {
                    self.region(&ji(&lp, i), r);
                }
            }
            if f.validity != FillValidity::Current {
                self.note(
                    Note::new(
                        "zone.fill_stale",
                        Stage::Check,
                        "the saved fill cannot be established as current",
                    )
                    .with_object(id)
                    .with_path(fp),
                );
            }
        }
    }

    fn keepout(&mut self, path: &str, b: &Board, id: &str, k: &Keepout) {
        self.id(path, id);
        if let Some(o) = &k.owner {
            self.object_ref(&j(path, "owner"), b, o);
        }
        for l in &k.layers {
            self.layer_ref(&j(path, "layers"), b, l, None);
        }
        if k.regions.is_empty() {
            self.err(
                "path.empty",
                &j(path, "regions"),
                "a keepout needs a region",
            );
        }
        for (i, r) in k.regions.iter().enumerate() {
            self.region(&ji(&j(path, "regions"), i), r);
        }
        if k.affects.is_empty() {
            self.err(
                "rule.selector",
                &j(path, "affects"),
                "a keepout must name the object classes it affects",
            );
        }
        for r in &k.rule_overrides {
            if !b.rules.contains_key(r) {
                self.err(
                    "ref.missing",
                    &j(path, "rule_overrides"),
                    "rule override does not exist",
                );
            }
        }
    }

    // ----- annotations -----
    fn text(&mut self, path: &str, doc: &Document, b: &Board, id: &str, t: &Text) {
        self.id(path, id);
        self.layer_ref(&j(path, "layer"), b, &t.layer, None);
        if let Some(o) = &t.owner {
            self.object_ref(&j(path, "owner"), b, o);
        }
        self.point(&j(path, "position"), &t.position);
        self.pos(&j(path, "size"), t.size);
        self.opt_pos(&j(path, "width"), t.width);
        self.opt_pos(&j(path, "pen_width"), t.pen_width);
        self.opt_pos(&j(path, "line_spacing"), t.line_spacing);
        self.opt_pos(&j(path, "wrap_width"), t.wrap_width);
        self.fin(&j(path, "rotation"), t.rotation);
        if let Some(e) = &t.expression {
            if e.resolved.is_none() {
                self.note(
                    Note::new(
                        "text.variable_unresolved",
                        Stage::Check,
                        "the expression is kept without a reliable value",
                    )
                    .with_object(id)
                    .with_path(path.to_string()),
                );
            }
        }
        if let Some(FontRef::TrueType { resource, name }) = &t.font {
            match resource {
                None if name.trim().is_empty() => self.err(
                    "font.unresolved",
                    &j(path, "font"),
                    "the TrueType font has no name and names no resource",
                ),
                None => self.note(
                    Note::new(
                        "resource.unresolved",
                        Stage::Check,
                        "the font is named, but its file is not in the document; nothing was \
                         looked up",
                    )
                    .with_object(id)
                    .with_path(j(path, "font")),
                ),
                Some(r) => match doc.resources.get(r) {
                    None => self.err(
                        "ref.missing",
                        &j(path, "font"),
                        "font resource does not exist",
                    ),
                    Some(res)
                        if !res.media_type.starts_with("font/")
                            && !res.media_type.contains("font") =>
                    {
                        self.err("ref.kind", &j(path, "font"), "the resource is not a font");
                    }
                    Some(_) => {}
                },
            }
        }
    }

    fn stroke(&mut self, path: &str, s: &Option<Stroke>) {
        if let Some(s) = s {
            self.pos(&j(path, "width"), s.width);
        }
    }

    fn graphic(&mut self, path: &str, b: &Board, id: &str, g: &Graphic, board_level: bool) {
        self.id(path, id);
        self.layer_ref(&j(path, "layer"), b, &g.layer, None);
        if board_level {
            if let Some(o) = &g.owner {
                self.object_ref(&j(path, "owner"), b, o);
            }
        }
        match &g.geometry {
            GraphicGeometry::Path { path: pth } => {
                self.path_(&j(&j(path, "geometry"), "path"), pth, Closure::Open)
            }
            GraphicGeometry::Area { region } => {
                self.region(&j(&j(path, "geometry"), "region"), region)
            }
        }
        self.stroke(&j(path, "stroke"), &g.stroke);
    }

    fn annotations(&mut self, path: &str, b: &Board) {
        for (id, f) in &b.frames {
            let p = j(&j(path, "frames"), id);
            self.id(&p, id);
            self.layer_ref(&j(&p, "layer"), b, &f.layer, None);
            self.point(&j(&p, "min"), &f.min);
            self.point(&j(&p, "max"), &f.max);
            if f.min.x >= f.max.x || f.min.y >= f.max.y {
                self.err(
                    "dimension.not_positive",
                    &p,
                    "frame minimum must be below its maximum",
                );
            }
            self.opt_nonneg(&j(&p, "padding"), f.padding);
            self.stroke(&j(&p, "border"), &f.border);
        }
        for (id, t) in &b.tables {
            let p = j(&j(path, "tables"), id);
            self.id(&p, id);
            self.layer_ref(&j(&p, "layer"), b, &t.layer, None);
            self.point(&j(&p, "position"), &t.position);
            for (i, w) in t.column_widths.iter().enumerate() {
                self.pos(&ji(&j(&p, "column_widths"), i), *w);
            }
            for (i, h) in t.row_heights.iter().enumerate() {
                self.pos(&ji(&j(&p, "row_heights"), i), *h);
            }
            if t.rows.len() != t.row_heights.len() {
                self.err(
                    "number.out_of_range",
                    &j(&p, "rows"),
                    "one row height per row",
                );
            }
            for (ri, row) in t.rows.iter().enumerate() {
                let mut cols: u64 = 0;
                for (ci, c) in row.iter().enumerate() {
                    let cp = ji(&j(&ji(&j(&p, "rows"), ri), "cells"), ci);
                    if c.row_span == 0
                        || c.col_span == 0
                        || ri as u64 + u64::from(c.row_span) > t.rows.len() as u64
                    {
                        self.err(
                            "number.out_of_range",
                            &cp,
                            "spans must be at least 1 and stay in the table",
                        );
                    }
                    cols += u64::from(c.col_span);
                }
                if cols > t.column_widths.len() as u64 {
                    self.err(
                        "number.out_of_range",
                        &ji(&j(&p, "rows"), ri),
                        "row has more columns than the table",
                    );
                }
            }
            self.stroke(&j(&p, "border"), &t.border);
        }
        for (id, bc) in &b.barcodes {
            let p = j(&j(path, "barcodes"), id);
            self.id(&p, id);
            self.layer_ref(&j(&p, "layer"), b, &bc.layer, None);
            self.point(&j(&p, "position"), &bc.position);
            self.fin(&j(&p, "rotation"), bc.rotation);
            if let Some(s) = &bc.size {
                self.pos(&j(&j(&p, "size"), "x"), s.x);
                self.pos(&j(&j(&p, "size"), "y"), s.y);
            }
            for (i, r) in bc.rendered.iter().enumerate() {
                self.region(&ji(&j(&p, "rendered"), i), r);
            }
        }
        for (id, d) in &b.dimensions {
            let p = j(&j(path, "dimensions"), id);
            self.id(&p, id);
            self.layer_ref(&j(&p, "layer"), b, &d.layer, None);
            if d.references.is_empty() {
                self.err(
                    "path.empty",
                    &j(&p, "references"),
                    "a dimension needs measured references",
                );
            }
            for (i, r) in d.references.iter().enumerate() {
                let rp = ji(&j(&p, "references"), i);
                match r {
                    DimensionTarget::Point { point } => self.point(&j(&rp, "point"), point),
                    DimensionTarget::Object { object } => {
                        self.object_ref(&j(&rp, "object"), b, object)
                    }
                }
            }
            if d.precision > 12 {
                self.err(
                    "number.out_of_range",
                    &j(&p, "precision"),
                    "precision is at most 12 digits",
                );
            }
            self.opt_nonneg(&j(&p, "tolerance"), d.tolerance);
            if d.units.is_empty() {
                self.err("id.empty", &j(&p, "units"), "units must not be empty");
            }
        }
    }

    fn body(&mut self, doc: &Document, path: &str, body: &Body) {
        let sp = j(path, "shape");
        match &body.shape {
            BodyShape::Model(m) => self.model(doc, &sp, m),
            BodyShape::Sphere { center, radius } => {
                for (i, c) in center.iter().enumerate() {
                    self.coord(&ji(&j(&sp, "center"), i), *c);
                }
                self.pos(&j(&sp, "radius"), *radius);
            }
            BodyShape::Extrusion { profile, z, height } => {
                self.region(&j(&sp, "profile"), profile);
                self.coord(&j(&sp, "z"), *z);
                self.pos(&j(&sp, "height"), *height);
            }
            BodyShape::Mesh { resource } => {
                if !doc.resources.contains_key(resource) {
                    self.err(
                        "ref.missing",
                        &j(&sp, "resource"),
                        "mesh resource does not exist",
                    );
                }
            }
        }
        if let Some(c) = &body.appearance {
            self.color(&j(path, "appearance"), c);
        }
    }
}

fn children<'a>(b: &'a Board, id: &str) -> Vec<&'a str> {
    b.groups
        .get(id)
        .map(|g| {
            g.members
                .iter()
                .filter(|m| m.kind == ObjectKind::Group)
                .map(|m| m.id.as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a board has the object a reference names.
pub(crate) fn object_exists(b: &Board, r: &ObjectRef) -> bool {
    let id = &r.id;
    match r.kind {
        ObjectKind::Component => b.components.contains_key(id),
        ObjectKind::Footprint => b.footprints.contains_key(id),
        ObjectKind::Route => b.routes.contains_key(id),
        ObjectKind::Via => b.vias.contains_key(id),
        ObjectKind::Zone => b.zones.contains_key(id),
        ObjectKind::CopperRegion => b.copper_regions.contains_key(id),
        ObjectKind::Keepout => b.keepouts.contains_key(id),
        ObjectKind::Text => b.texts.contains_key(id),
        ObjectKind::Graphic => b.graphics.contains_key(id),
        ObjectKind::Frame => b.frames.contains_key(id),
        ObjectKind::Table => b.tables.contains_key(id),
        ObjectKind::Barcode => b.barcodes.contains_key(id),
        ObjectKind::Dimension => b.dimensions.contains_key(id),
        ObjectKind::Net => b.nets.contains_key(id),
        ObjectKind::Group => b.groups.contains_key(id),
        ObjectKind::Drill => b.drills.iter().any(|d| &d.id == id),
        ObjectKind::Body => b.bodies.contains_key(id),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
