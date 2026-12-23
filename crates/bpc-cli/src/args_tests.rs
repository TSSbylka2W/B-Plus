use crate::args::{Command, parse};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn parses_ir_and_doctor() {
    assert_eq!(parse(args(&["doctor"])), Ok(Command::Doctor));
    assert_eq!(
        parse(args(&["ir", "examples/hello.bplus"])),
        Ok(Command::Ir("examples/hello.bplus".to_owned()))
    );
    assert!(parse(args(&["doctor", "extra"])).is_err());
    assert_eq!(
        parse(args(&["strict", "a.bplus"])),
        Ok(Command::Strict("a.bplus".to_owned()))
    );
    assert_eq!(
        parse(args(&["cfg", "a.bplus"])),
        Ok(Command::Cfg("a.bplus".to_owned()))
    );
    assert_eq!(
        parse(args(&["dom", "a.bplus"])),
        Ok(Command::Dom("a.bplus".to_owned()))
    );
    assert_eq!(
        parse(args(&["loops", "a.bplus"])),
        Ok(Command::Loops("a.bplus".to_owned()))
    );
    assert_eq!(
        parse(args(&["hir", "a.bplus"])),
        Ok(Command::Hir("a.bplus".to_owned()))
    );
    assert_eq!(
        parse(args(&["bir", "a.bplus"])),
        Ok(Command::Bir("a.bplus".to_owned()))
    );
    assert_eq!(
        parse(args(&["bpl", "a.bplus"])),
        Ok(Command::Bir("a.bplus".to_owned()))
    );
}

#[test]
fn parses_graph_command() {
    assert_eq!(
        parse(args(&["graph", "a.bplus"])),
        Ok(Command::Graph {
            path: "a.bplus".to_owned(),
            html: false,
            output: None,
        })
    );
    assert_eq!(
        parse(args(&["graph", "--html", "-o", "g.html", "a.bplus"])),
        Ok(Command::Graph {
            path: "a.bplus".to_owned(),
            html: true,
            output: Some("g.html".to_owned()),
        })
    );
    assert!(parse(args(&["graph", "--svg", "a.bplus"])).is_err());
    assert!(parse(args(&["graph"])).is_err());
}

#[test]
fn parses_fmt_and_explain() {
    assert_eq!(
        parse(args(&["fmt", "a.bplus"])),
        Ok(Command::Fmt {
            path: "a.bplus".to_owned(),
            write: false
        })
    );
    assert_eq!(
        parse(args(&["fmt", "--write", "a.bplus"])),
        Ok(Command::Fmt {
            path: "a.bplus".to_owned(),
            write: true
        })
    );
    assert!(parse(args(&["fmt"])).is_err());
    assert_eq!(
        parse(args(&["fix", "a.bplus"])),
        Ok(Command::Fix {
            path: "a.bplus".to_owned(),
            write: false
        })
    );
    assert_eq!(
        parse(args(&["fix", "--write", "a.bplus"])),
        Ok(Command::Fix {
            path: "a.bplus".to_owned(),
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
        parse(args(&["dll", "a.bplus"])),
        Ok(Command::Dll {
            path: "a.bplus".to_owned(),
            output: None,
            exports: Vec::new()
        })
    );
    assert_eq!(
        parse(args(&[
            "dll",
            "a.bplus",
            "-o",
            "out.dll",
            "-exports",
            "b, a",
            "--exports=c"
        ])),
        Ok(Command::Dll {
            path: "a.bplus".to_owned(),
            output: Some("out.dll".to_owned()),
            exports: vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]
        })
    );
    assert!(parse(args(&["dll"])).is_err());
    assert!(parse(args(&["dll", "a.bplus", "-o"])).is_err());
    assert!(parse(args(&["dll", "a.bplus", "--bogus"])).is_err());
}

#[test]
fn parses_hlsl_options() {
    assert_eq!(
        parse(args(&["hlsl", "a.bplus"])),
        Ok(Command::Hlsl {
            path: "a.bplus".to_owned(),
            output: None
        })
    );
    assert_eq!(
        parse(args(&["hlsl", "a.bplus", "-o", "out.hlsl"])),
        Ok(Command::Hlsl {
            path: "a.bplus".to_owned(),
            output: Some("out.hlsl".to_owned())
        })
    );
    assert!(parse(args(&["hlsl"])).is_err());
    assert!(parse(args(&["hlsl", "a.bplus", "-o"])).is_err());
    assert!(parse(args(&["hlsl", "a.bplus", "--bogus"])).is_err());
}

#[test]
fn parses_backend_and_release_flags() {
    assert_eq!(
        parse(args(&["run", "a.bplus"])),
        Ok(Command::Run {
            path: "a.bplus".to_owned(),
            target: None,
            output: None,
            backend: None,
            release: false,
            freestanding: None,
            opt_report: false
        })
    );
    assert_eq!(
        parse(args(&[
            "run",
            "a.bplus",
            "--backend=llvm",
            "--release",
            "-o",
            "out.exe"
        ])),
        Ok(Command::Run {
            path: "a.bplus".to_owned(),
            target: None,
            output: Some("out.exe".to_owned()),
            backend: Some(crate::args::Backend::Llvm),
            release: true,
            freestanding: None,
            opt_report: false
        })
    );
    assert_eq!(
        parse(args(&[
            "run",
            "a.bplus",
            "--backend",
            "native",
            "--release"
        ])),
        Ok(Command::Run {
            path: "a.bplus".to_owned(),
            target: None,
            output: None,
            backend: Some(crate::args::Backend::Native),
            release: true,
            freestanding: None,
            opt_report: false
        })
    );
    assert!(parse(args(&["run", "a.bplus", "--backend=wasm"])).is_err());
    assert!(parse(args(&["run", "a.bplus", "--backend"])).is_err());
    assert_eq!(
        parse(args(&["run", "a.bplus", "--opt-report"])),
        Ok(Command::Run {
            path: "a.bplus".to_owned(),
            target: None,
            output: None,
            backend: None,
            release: false,
            freestanding: None,
            opt_report: true
        })
    );
    assert_eq!(
        parse(args(&["build", "a.bplus", "--opt-report"])),
        Ok(Command::Build {
            path: "a.bplus".to_owned(),
            target: None,
            output: None,
            backend: None,
            release: false,
            freestanding: None,
            opt_report: true
        })
    );
    assert_eq!(
        parse(args(&["emit-llvm", "a.bplus"])),
        Ok(Command::EmitLlvm {
            path: "a.bplus".to_owned(),
            output: None
        })
    );
    assert_eq!(
        parse(args(&["emit-llvm", "a.bplus", "-o", "a.ll"])),
        Ok(Command::EmitLlvm {
            path: "a.bplus".to_owned(),
            output: Some("a.ll".to_owned())
        })
    );
    assert!(parse(args(&["emit-llvm"])).is_err());
    assert!(parse(args(&["emit-llvm", "a.bplus", "--bogus"])).is_err());
}

#[test]
fn parses_freestanding_flags() {
    assert_eq!(
        parse(args(&["run", "a.bplus", "--target", "x86_64-none"])),
        Ok(Command::Run {
            path: "a.bplus".to_owned(),
            target: Some(crate::args::Target::X86_64None),
            output: None,
            backend: None,
            release: false,
            freestanding: Some(crate::args_free::FreeOptions::default()),
            opt_report: false
        })
    );
    assert_eq!(
        parse(args(&[
            "run",
            "a.bplus",
            "--freestanding",
            "--flat",
            "--base",
            "0x10000",
            "--entry=kernel_main",
            "-o",
            "kernel.bin"
        ])),
        Ok(Command::Run {
            path: "a.bplus".to_owned(),
            target: Some(crate::args::Target::X86_64None),
            output: Some("kernel.bin".to_owned()),
            backend: None,
            release: false,
            freestanding: Some(crate::args_free::FreeOptions {
                flat: true,
                base: Some(0x1_0000),
                entry: Some("kernel_main".to_owned())
            }),
            opt_report: false
        })
    );
    assert!(parse(args(&["run", "a.bplus", "--flat"])).is_err());
    assert!(parse(args(&["run", "a.bplus", "--base=12x"])).is_err());
    assert!(
        parse(args(&[
            "run",
            "a.bplus",
            "--freestanding",
            "--target",
            "linux"
        ]))
        .is_err()
    );
    assert!(parse(args(&["run", "a.bplus", "--entry", "bad name"])).is_err());
}
