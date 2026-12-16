use crate::args::{Command, parse};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn parses_ir_and_doctor() {
    assert_eq!(parse(args(&["doctor"])), Ok(Command::Doctor));
    assert_eq!(
        parse(args(&["ir", "examples/hello.b+"])),
        Ok(Command::Ir("examples/hello.b+".to_owned()))
    );
    assert!(parse(args(&["doctor", "extra"])).is_err());
    assert_eq!(
        parse(args(&["strict", "a.b+"])),
        Ok(Command::Strict("a.b+".to_owned()))
    );
    assert_eq!(
        parse(args(&["cfg", "a.b+"])),
        Ok(Command::Cfg("a.b+".to_owned()))
    );
    assert_eq!(
        parse(args(&["dom", "a.b+"])),
        Ok(Command::Dom("a.b+".to_owned()))
    );
    assert_eq!(
        parse(args(&["loops", "a.b+"])),
        Ok(Command::Loops("a.b+".to_owned()))
    );
    assert_eq!(
        parse(args(&["hir", "a.b+"])),
        Ok(Command::Hir("a.b+".to_owned()))
    );
    assert_eq!(
        parse(args(&["bir", "a.b+"])),
        Ok(Command::Bir("a.b+".to_owned()))
    );
    assert_eq!(
        parse(args(&["bpl", "a.b+"])),
        Ok(Command::Bir("a.b+".to_owned()))
    );
}

#[test]
fn parses_fmt_and_explain() {
    assert_eq!(
        parse(args(&["fmt", "a.b+"])),
        Ok(Command::Fmt {
            path: "a.b+".to_owned(),
            write: false
        })
    );
    assert_eq!(
        parse(args(&["fmt", "--write", "a.b+"])),
        Ok(Command::Fmt {
            path: "a.b+".to_owned(),
            write: true
        })
    );
    assert!(parse(args(&["fmt"])).is_err());
    assert_eq!(
        parse(args(&["fix", "a.b+"])),
        Ok(Command::Fix {
            path: "a.b+".to_owned(),
            write: false
        })
    );
    assert_eq!(
        parse(args(&["fix", "--write", "a.b+"])),
        Ok(Command::Fix {
            path: "a.b+".to_owned(),
            write: true
        })
    );
    assert!(parse(args(&["fix"])).is_err());
    assert_eq!(
        parse(args(&["explain", "E0301"])),
        Ok(Command::Explain {
            code: "E0301".to_owned(),
            json: false
        })
    );
    assert_eq!(
        parse(args(&["explain", "301", "--format=json"])),
        Ok(Command::Explain {
            code: "301".to_owned(),
            json: true
        })
    );
    assert!(parse(args(&["explain"])).is_err());
    assert!(parse(args(&["explain", "E0301", "--format=xml"])).is_err());
}

#[test]
fn parses_dll_options() {
    assert_eq!(
        parse(args(&["dll", "a.b+"])),
        Ok(Command::Dll {
            path: "a.b+".to_owned(),
            output: None,
            exports: Vec::new()
        })
    );
    assert_eq!(
        parse(args(&[
            "dll",
            "a.b+",
            "-o",
            "out.dll",
            "-exports",
            "b, a",
            "--exports=c"
        ])),
        Ok(Command::Dll {
            path: "a.b+".to_owned(),
            output: Some("out.dll".to_owned()),
            exports: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]
        })
    );
    assert!(parse(args(&["dll"])).is_err());
    assert!(parse(args(&["dll", "a.b+", "-o"])).is_err());
    assert!(parse(args(&["dll", "a.b+", "--bogus"])).is_err());
}

#[test]
fn parses_hlsl_options() {
    assert_eq!(
        parse(args(&["hlsl", "a.b+"])),
        Ok(Command::Hlsl {
            path: "a.b+".to_owned(),
            output: None
        })
    );
    assert_eq!(
        parse(args(&["hlsl", "a.b+", "-o", "out.hlsl"])),
        Ok(Command::Hlsl {
            path: "a.b+".to_owned(),
            output: Some("out.hlsl".to_owned())
        })
    );
    assert!(parse(args(&["hlsl"])).is_err());
    assert!(parse(args(&["hlsl", "a.b+", "-o"])).is_err());
    assert!(parse(args(&["hlsl", "a.b+", "--bogus"])).is_err());
}
