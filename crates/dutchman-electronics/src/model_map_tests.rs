#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Color changes share matching and precedence with model choices.
use super::*;
use crate::standard::Bodies;
use board_model::Color;
#[cfg(feature = "kicad")]
use board_model::InputFormat;

const BLACK: Color = Color {
    r: 0,
    g: 0,
    b: 0,
    opacity: None,
};

fn table(text: &str) -> ModelMap {
    ModelMap::parse(text, Path::new("")).unwrap()
}

#[test]
fn bad_colors_have_line_numbers_and_duplicate_columns_are_errors() {
    for color in [
        "black",
        "#123",
        "#1234567",
        "#12345g",
        "123456",
        "#12345678",
    ] {
        let error =
            ModelMap::parse(&format!("reference,color\nR1,{color}\n"), Path::new("")).unwrap_err();
        assert!(
            error.contains("line 2") && error.contains("#RRGGBB"),
            "{error}"
        );
    }
    assert!(ModelMap::parse("reference,color,COLOR\n", Path::new("")).is_err());
    assert_eq!(
        table("reference,color\nR1,#aBcD12\n").rows[0].color,
        Some(Color {
            r: 171,
            g: 205,
            b: 18,
            opacity: None
        })
    );
}

#[test]
fn empty_model_with_color_keeps_body_but_without_color_hides_it() {
    let mut original = ReadOutcome::default();
    original
        .board
        .components
        .push(super::tests::part("R1", "odd", ""));
    let model = ModelRef {
        name: "ball".into(),
        source: ModelSource::Sphere {
            center: board_model::Point::default(),
            z: 1.0,
            radius: 0.5,
        },
        offset: [1.0, 2.0, 3.0],
        rotation_deg: [0.0; 3],
        scale: [1.0; 3],
        color: None,
        opacity: None,
    };
    original.board.components[0].models.push(model.clone());
    let mut kept = original.clone();
    table("reference,model,color\nR1,,#000000\n")
        .apply("any", &mut kept)
        .unwrap();
    assert!(!kept.board.components[0].models_hidden);
    let mut expected = model;
    expected.color = Some(BLACK);
    assert_eq!(kept.board.components[0].models, [expected]);
    for csv in [
        "reference,model\nR1,\n",
        "reference,model,color\nR1,,\n",
        "reference,model,color\nR1,none,#000000\n",
    ] {
        let mut hidden = original.clone();
        table(csv).apply("any", &mut hidden).unwrap();
        assert!(hidden.board.components[0].models_hidden);
        assert!(hidden.board.components[0].models.is_empty());
    }
}

#[cfg(feature = "kicad")]
fn resistor() -> ReadOutcome {
    let bytes = include_bytes!("../../kicad-pcb/tests/boards/one-resistor.kicad_pcb");
    let mut out = kicad_pcb::KiCad.read(bytes).unwrap();
    // Model lookup has failed; the standard body is the fallback for this fixture's pads.
    out.board.components[0].models.clear();
    out
}

#[cfg(feature = "kicad")]
#[test]
fn the_standard_body_changes_color_and_its_leads_keep_their_geometry_and_color() {
    let mut out = resistor();
    let found = crate::standard::Recognizer::new(&out.board)
        .recognize(&out.board.components[0])
        .unwrap();
    let expected = board_step::solids(&found.leads, "expected", "leads")
        .unwrap()
        .text;
    table("reference,color\nR1,#000000\n")
        .apply("any", &mut out)
        .unwrap();
    let part = &out.board.components[0];
    assert_eq!(part.models.len(), 2);
    assert_eq!(part.models[0].color, Some(BLACK));
    assert_eq!(
        crate::colors::hex(&part.models[1].color.unwrap()),
        found.leads_look.color
    );
    let ModelSource::Embedded { id } = &part.models[1].source else {
        panic!("embedded leads")
    };
    let step = &out.models.iter().find(|m| &m.id == id).unwrap().step;
    let points = |text: &str| {
        text.lines()
            .filter(|l| l.contains("CARTESIAN_POINT"))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        points(std::str::from_utf8(step).unwrap()),
        points(&expected)
    );
}

#[cfg(feature = "kicad")]
#[test]
fn an_empty_color_column_keeps_the_package_byte_for_byte() {
    let path = Path::new("board.kicad_pcb");
    let bytes = include_bytes!("../../kicad-pcb/tests/boards/one-resistor.kicad_pcb");
    let build = |csv| {
        crate::package::build_selected(
            path,
            bytes,
            &[],
            &[],
            &crate::package::Selection {
                model_map: Some(&table(csv)),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let old = build("reference,model\nR1,none\n");
    let empty = build("reference,model,color\nR1,none,\n");
    assert_eq!(old.manifest, empty.manifest);
    assert_eq!(old.files, empty.files);
}

#[test]
fn shared_model_files_are_copied_only_for_the_colored_instance() {
    let step =
        b"ISO-10303-21;HEADER;ENDSEC;DATA;#1=COLOUR_RGB('',1.,0.,0.);ENDSEC;END-ISO-10303-21;";
    let model = ModelRef {
        name: "part.step".into(),
        source: ModelSource::Embedded {
            id: "original".into(),
        },
        offset: [0.0; 3],
        rotation_deg: [0.0; 3],
        scale: [1.0; 3],
        color: None,
        opacity: None,
    };
    let mut out = ReadOutcome::default();
    for name in ["J1", "J2"] {
        let mut part = super::tests::part(name, "test", "");
        part.models.push(model.clone());
        out.board.components.push(part);
    }
    out.models.push(EmbeddedModel {
        id: "original".into(),
        name: "part.step".into(),
        step: step.to_vec(),
    });
    table("reference,color\nJ1,#000000\n")
        .apply("any", &mut out)
        .unwrap();
    assert_eq!(out.board.components[1].models, [model]);
    assert_eq!(out.models[0].step, step);
    assert_eq!(out.board.components[0].models[0].color, Some(BLACK));
    assert_eq!(out.models.len(), 2);
}

#[test]
fn multicolor_step_warns_and_stays_whole() {
    let mut out = ReadOutcome::default();
    let step = b"ISO-10303-21;HEADER;ENDSEC;DATA;#1=COLOUR_RGB('',1.,0.,0.);#2=COLOUR_RGB('',0.,1.,0.);ENDSEC;END-ISO-10303-21;";
    let mut part = super::tests::part("J1", "test", "");
    part.models.push(ModelRef {
        name: "plug.step".into(),
        source: ModelSource::Embedded { id: "plug".into() },
        offset: [0.0; 3],
        rotation_deg: [0.0; 3],
        scale: [1.0; 3],
        color: None,
        opacity: None,
    });
    out.board.components.push(part);
    out.models.push(EmbeddedModel {
        id: "plug".into(),
        name: "plug.step".into(),
        step: step.to_vec(),
    });
    let before = out.board.clone();
    table("reference,color\nJ1,#000000\n")
        .apply("any", &mut out)
        .unwrap();
    assert_eq!(out.board, before);
    assert_eq!(out.models[0].step, step);
    assert!(out.notes.iter().any(|n| n.severity == Severity::Warning
        && n.message.contains("line 2")
        && n.message.contains("several colors")));
}

#[test]
fn looking_up_a_colored_parts_file_leaves_the_other_links_alone() {
    let link = |name: &str| ModelRef {
        name: name.into(),
        source: ModelSource::External {
            file: name.into(),
            checksum: None,
        },
        offset: [0.0; 3],
        rotation_deg: [0.0; 3],
        scale: [1.0; 3],
        color: None,
        opacity: None,
    };
    let mut out = ReadOutcome::default();
    for name in ["J1", "J2"] {
        let mut part = super::tests::part(name, "test", "");
        part.models.push(link(name));
        out.board.components.push(part);
    }
    out.board.free_models.push(link("free"));
    let before = out.board.clone();
    let changes = table("reference,color\nJ1,#000000\n")
        .apply_selected("any", None, &mut out)
        .unwrap();
    let others = changes.set_aside_others(&mut out);
    assert_eq!(out.board.components[0].models, [link("J1")]);
    assert!(out.board.components[1].models.is_empty() && out.board.free_models.is_empty());
    others.put_back(&mut out);
    assert_eq!(out.board, before);
}

#[test]
fn no_bodies_policy_does_not_materialize_a_colored_body() {
    let mut out = ReadOutcome::default();
    out.board
        .components
        .push(super::tests::part("J1", "test", ""));
    let changes = table("reference,color\nJ1,#000000\n")
        .apply_selected("any", None, &mut out)
        .unwrap();
    changes.apply(&mut out, Bodies::None);
    assert!(out.models.is_empty());
}

#[test]
fn a_table_model_and_color_are_applied_together_and_multicolor_warns() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.lane")
        .join(format!("model-map-color-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, colors, warning) in [
        ("single", "#1=COLOUR_RGB('',1.,0.,0.);", false),
        (
            "multiple",
            "#1=COLOUR_RGB('',1.,0.,0.);#2=COLOUR_RGB('',0.,1.,0.);",
            true,
        ),
    ] {
        let step = format!("ISO-10303-21;HEADER;ENDSEC;DATA;{colors}ENDSEC;END-ISO-10303-21;");
        std::fs::write(dir.join(format!("{name}.step")), &step).unwrap();
        let map = ModelMap::parse(
            &format!("reference,model,color\nJ1,{name}.step,#000000\n"),
            &dir,
        )
        .unwrap();
        let mut out = ReadOutcome::default();
        out.board
            .components
            .push(super::tests::part("J1", "test", ""));
        map.apply("any", &mut out).unwrap();
        assert_eq!(
            out.board.components[0].models[0].color,
            (!warning).then_some(BLACK)
        );
        assert_eq!(
            out.notes
                .iter()
                .any(|n| n.severity == Severity::Warning && n.message.contains("several colors")),
            warning
        );
        assert_eq!(out.models[0].step, step.as_bytes());
    }
}

#[cfg(feature = "librepcb")]
#[test]
fn a_color_only_row_uses_the_selected_board_name() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../librepcb/tests/boards/version-2");
    let mut out = crate::librepcb_project::read(&path, None).unwrap().unwrap();
    let part = out
        .board
        .components
        .iter_mut()
        .find(|p| p.designator == "U1")
        .unwrap();
    part.models = vec![ModelRef {
        name: "body".into(),
        source: ModelSource::Sphere {
            center: board_model::Point::default(),
            z: 0.5,
            radius: 0.5,
        },
        offset: [0.0; 3],
        rotation_deg: [0.0; 3],
        scale: [1.0; 3],
        color: None,
        opacity: None,
    }];
    table("board,reference,color\nMAIN,U1,#000000\n")
        .apply_path(&path, None, &mut out)
        .unwrap()
        .apply(&mut out, Bodies::Standard);
    assert_eq!(
        out.board
            .components
            .iter()
            .find(|p| p.designator == "U1")
            .unwrap()
            .models[0]
            .color,
        Some(BLACK)
    );
}
