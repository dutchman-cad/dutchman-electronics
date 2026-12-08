//! Export neutral reader geometry for measurement, before any drawing budgets apply.
use board_model::InputFormat;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("expected board or job")?;
    let path = Path::new(&path);
    let bytes = dutchman_electronics::package::read_file(path)?;
    let outcome = if path.extension().is_some_and(|e| e == "brd") {
        eagle_brd::Eagle.read(&bytes)?
    } else {
        let parent = path.parent().ok_or("job has no parent")?;
        let mut files = Vec::new();
        for entry in std::fs::read_dir(parent)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                files.push(gerber::SetFile {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    bytes: dutchman_electronics::package::read_file(&entry.path())?,
                });
            }
        }
        let name = path
            .file_name()
            .ok_or("job has no name")?
            .to_string_lossy();
        gerber::read_set(&name, &files)?
    };
    serde_json::to_writer(std::io::stdout().lock(), &outcome)?;
    Ok(())
}
