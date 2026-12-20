use std::fs;
use std::path::Path;

const STARTER: &str = "fn main() {\n    print(\"hello from B-Plus\")\n}\n";

pub fn run(target: Option<&str>) -> Result<String, String> {
    let directory = target.unwrap_or(".");
    let dir = Path::new(directory);
    fs::create_dir_all(dir).map_err(|error| format!("cannot create `{directory}`: {error}"))?;
    let source = dir.join("main.bplus");
    if source.exists() {
        return Err(format!("`{}` already exists", source.display()));
    }
    fs::write(&source, STARTER.as_bytes())
        .map_err(|error| format!("cannot write `{}`: {error}", source.display()))?;
    let guide = dir.join("llms.txt");
    if !guide.exists() {
        fs::write(&guide, crate::llms::GUIDE.as_bytes())
            .map_err(|error| format!("cannot write `{}`: {error}", guide.display()))?;
    }
    Ok(format!(
        "created {}\ncreated {}\n",
        source.display(),
        guide.display()
    ))
}
