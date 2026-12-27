use std::fs;
use std::path::Path;

const STARTER: &str = r#"#[align(64)]
struct Greeting {
    code: i64
}

view struct GreetingView {
    code: i64
}

#[init_alloc]
fn start_arena() -> Aligned<64, [8]i64> {
    let buffer: Aligned<64, [8]i64> = [0, 0, 0, 0, 0, 0, 0, 0]
    return buffer
}

fn slot(buffer: Aligned<64, [8]i64>, index: i64[0..8]) -> i64 {
    return buffer[index]
}

fn select_code(value: i64, fallback: i64, bias: i64) -> i64 {
    return when {
        value < 0 => fallback + bias,
        value == 0 => bias,
        otherwise => value + bias
    }
}

fn main() {
    var greeting: Greeting = Greeting { code: 0 }
    let greeting_view: *GreetingView = (&mut greeting) as *GreetingView
    let buffer: Aligned<64, [8]i64> = start_arena()
    let total: i64 = select_code(
        value: slot(buffer: buffer, index: 0),
        fallback: 40,
        bias: 2
    )
    let message: string = when {
        total + (*greeting_view).code > 0 => "hello from B-Plus",
        otherwise => "hello from B-Plus"
    }
    print(message)
}
"#;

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
