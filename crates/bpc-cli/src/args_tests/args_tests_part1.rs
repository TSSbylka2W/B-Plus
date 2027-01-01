use super::*;
#[test]
pub fn parses_freestanding_flags() {
    assert_eq!(
        parse(args(&["run", "a.bplus", "--target", "x86_64-none"])),
        Ok(Command::Run {
            path: "a.bplus".to_owned(),
            target: Some(crate::args::Target::X86_64None),
            output: None,
            backend: None,
            release: false,
            profile: false,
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
            profile: false,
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
