#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

//! Original hand-written Gerber texts, released under CC0 1.0 (public domain).
//! Both files flash a 1 mm circle at the origin; only their names differ.

use board_model::{DrawnAs, LayerMap};
use gerber::{
    read_set, read_set_for_design, read_set_for_design_mapped, read_set_mapped, set_layers,
    set_layers_mapped, SetFile,
};

fn files() -> Vec<SetFile> {
    ["top.gbr", "top-old.gbr"].into_iter().map(|name| SetFile {
        name: name.into(),
        bytes: b"%TF.FileFunction,Copper,L1,Top*%\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\nX0Y0D03*\nM02*\n".to_vec(),
    }).collect()
}

#[test]
fn listing_shared_roles_does_not_assemble_a_board_or_choose_a_file() {
    let files = files();
    let listed = set_layers(&files).unwrap();
    assert_eq!(listed.len(), 2);
    for (row, file) in listed.iter().zip(&files) {
        assert_eq!(row.name, file.name);
        assert_eq!(row.drawn_as, DrawnAs::Copper(Some(1)));
        assert_eq!(row.role_source.as_deref(), Some("attribute"));
    }
    for read in [read_set, read_set_for_design] {
        let error = read("top.gbr", &files).unwrap_err().to_string();
        for wanted in ["top.gbr", "top-old.gbr", "layers", "--layer", "--layer-map"] {
            assert!(error.contains(wanted), "{wanted}: {error}");
        }
    }
    for role in ["none", "copper-2"] {
        let mapping = LayerMap::parse(&format!("top.gbr=copper-1\ntop-old.gbr={role}")).unwrap();
        let listed = set_layers_mapped(&files, &mapping).unwrap();
        assert_eq!(listed[0].drawn_as, DrawnAs::Copper(Some(1)));
        assert_eq!(
            listed[1].drawn_as,
            if role == "none" {
                DrawnAs::LeftOut
            } else {
                DrawnAs::Copper(Some(2))
            }
        );
        assert!(read_set_mapped("top.gbr", &files, &mapping).is_ok());
        assert!(read_set_for_design_mapped("top.gbr", &files, &mapping).is_ok());
    }
}
