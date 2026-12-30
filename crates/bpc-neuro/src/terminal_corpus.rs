pub const COMMON_COMMANDS: &[&str] = &[
    "cargo build",
    "cargo build --release",
    "cargo check -p bpc-neuro",
    "cargo test --workspace",
    "cargo clippy -- -D warnings",
    "cargo fmt --check",
    "rustc --version",
    "rustc --edition 2024",
    "bpc check",
    "bpc test",
    "bpc ptx",
    "bpc spirv",
    "bpc neuro train --steps 100",
    "git status",
    "git diff",
    "git log --oneline",
    "git add",
    "git commit -m",
    "git push",
    "clang --version",
    "nvidia-smi",
    "vulkaninfo",
];

pub const UNIX_COMMANDS: &[&str] = &[
    "bash",
    "zsh",
    "sh -c",
    "ls -la",
    "cd /usr/local/bin",
    "cat Cargo.toml",
    "rm -rf target",
    "cp source.rs backup.rs",
    "mv old.rs new.rs",
    "mkdir -p crates/bpc-neuro/src",
    "grep -rn \"error\" crates/",
    "rg -n \"fn main\" crates/",
    "sed -n '1,40p' crates/bpc-cli/src/main.rs",
    "awk '{print $1}' output.log",
    "find . -name \"*.rs\"",
    "find /usr/local -type f",
    "chmod +x target/release/bpc",
    "chown user:group file",
    "ldd target/release/bpc",
    "otool -L target/release/bpc",
    "nm -gU target/release/bpc",
    "objdump -d target/release/bpc",
    "export PATH=\"$PATH:/usr/local/bin\"",
    "echo \"$PATH\"",
    "echo \"$LD_LIBRARY_PATH\"",
    "echo \"$DYLD_LIBRARY_PATH\"",
    "LD_LIBRARY_PATH=/usr/local/lib:$LD_LIBRARY_PATH ./bpc",
    "DYLD_LIBRARY_PATH=/opt/homebrew/lib:$DYLD_LIBRARY_PATH ./bpc",
    "pkg-config --libs",
    "xcrun --find clang",
    "codesign --verify bpc",
    "install_name_tool -change old new bpc",
    "make -j8",
    "cmake --build build",
    "tar -xzf archive.tar.gz",
    "curl -L https://example.invalid/file",
];

pub const WINDOWS_COMMANDS: &[&str] = &[
    "powershell",
    "pwsh",
    "Get-ChildItem -Recurse",
    "Get-ChildItem C:\\B-Plus",
    "Get-ChildItem -Path C:\\B-Plus -Filter *.rs",
    "Get-Content C:\\B-Plus\\Cargo.toml",
    "Set-Location C:\\B-Plus",
    "dir",
    "cmd /c dir",
    "Remove-Item -Recurse -Force target",
    "Copy-Item source.rs backup.rs",
    "Move-Item old.rs new.rs",
    "New-Item -ItemType Directory -Force build",
    "Select-String -Path crates\\**\\*.rs -Pattern \"fn main\"",
    "Select-String -Path C:\\B-Plus\\Cargo.toml -Pattern \"workspace\"",
    "where.exe cargo",
    "$env:PATH -split ';'",
    "$env:PATH = \"C:\\B-Plus\\target\\debug;$env:PATH\"",
    "C:\\B-Plus\\target\\debug\\bpc.exe",
    "C:\\Users\\user\\AppData\\Local\\Temp",
    "set PATH=%PATH%;C:\\B-Plus\\target\\debug",
];

pub const LINUX_PATHS: &[&str] = &[
    "/usr/bin",
    "/usr/local/bin",
    "/usr/lib",
    "/usr/local/lib",
    "/etc/ld.so.conf",
    "/tmp/bpc",
    "/opt/bpc/bin",
    "~/",
    "~/.config/bpc/config.toml",
    "~/.cargo/bin/cargo",
    "~/.local/bin/bpc",
    "$HOME",
    "$PATH",
    "$LD_LIBRARY_PATH",
    "./target/release/bpc",
    "../crates/bpc-neuro/src",
];

pub const MACOS_PATHS: &[&str] = &[
    "/opt/homebrew/bin",
    "/opt/homebrew/lib",
    "/usr/local/opt/llvm/bin",
    "/Applications/BPC.app",
    "/Library/Frameworks",
    "~/Library/Application Support/bpc",
    "~/.config/bpc/config.toml",
    "~/.zshrc",
    "$DYLD_LIBRARY_PATH",
    "$DYLD_FALLBACK_LIBRARY_PATH",
];

pub const WINDOWS_PATHS: &[&str] = &[
    "C:\\B-Plus",
    "C:\\B-Plus\\crates\\bpc-neuro\\src",
    "C:\\B-Plus\\target\\debug\\bpc.exe",
    "C:\\Users\\user\\AppData\\Local",
    "C:\\Users\\user\\.cargo\\bin",
    "C:\\Windows\\System32",
    "%PATH%",
    "%USERPROFILE%",
    "%TEMP%",
    "$env:PATH",
    ".\\target\\debug\\bpc.exe",
    "..\\crates\\bpc-neuro\\src",
];

pub const SHELL_SYNTAX: &[&str] = &[
    "command1 | command2",
    "cargo build && cargo test",
    "cargo test || echo failed",
    "cargo check > build.log 2>&1",
    "cargo build >> build.log",
    "$(cargo --version)",
    "`rustc --version`",
    "echo $?",
    "for file in *.rs; do echo \"$file\"; done",
    "if [ -f Cargo.toml ]; then cargo test; fi",
    "Get-ChildItem *.rs | Select-String \"fn\"",
    "Get-Content build.log -Tail 50",
    "cargo test *> test.log",
    "git diff --stat; git status --short",
];

pub const DIAGNOSTICS: &[&str] = &[
    "error[E0308]: mismatched types",
    "error[E0382]: borrow of moved value",
    "error[E0502]: cannot borrow as mutable",
    "error[E0599]: no method named",
    "error[E0432]: unresolved import",
    "error[E0425]: cannot find value",
    "error: could not compile `bpc-neuro` due to 2 previous errors",
    "warning: unused variable `value`",
    "warning: unused import",
    "help: consider borrowing here",
    "note: move occurs because value has type",
    "bpc::E0520",
    "bpc::E0521 E0522 E0523 E0524 E0525 E0526 E0527 E0528 E0529 E0530",
    "bpc::E0531 E0532 E0533 E0534 E0535 E0536 E0537 E0538 E0539 E0540",
    "bpc::E0541 E0542 E0543 E0544 E0545 E0546 E0547 E0548 E0549 E0550",
    "bpc::E0551 E0552 E0553 E0554 E0555 E0556 E0557 E0558 E0559 E0560",
    "bpc::E0561 E0562 E0563 E0564 E0565 E0566 E0567 E0568 E0569 E0570",
    "bpc::E0571 E0572 E0573 E0574 E0575 E0576 E0577 E0578 E0579 E0580",
    "bpc::E0581 E0582 E0583 E0584",
    "error: expected `;`, found `}`",
    "error: duplicate definitions with name",
    "--explain E0308",
];

fn group(items: &[&str]) -> String {
    items.join("\n")
}

pub fn terminal_documents() -> Vec<String> {
    vec![
        group(COMMON_COMMANDS),
        group(UNIX_COMMANDS),
        group(WINDOWS_COMMANDS),
        group(LINUX_PATHS),
        group(MACOS_PATHS),
        group(WINDOWS_PATHS),
        group(SHELL_SYNTAX),
        group(DIAGNOSTICS),
    ]
}

pub fn terminal_text() -> String {
    terminal_documents().join("\n")
}

#[cfg(test)]
mod tests {
    use super::{terminal_documents, terminal_text};

    #[test]
    fn covers_three_operating_systems() {
        let text = terminal_text();
        for required in [
            "cargo build",
            "rustc --version",
            "bpc check",
            "git diff",
            "clang --version",
            "nvidia-smi",
            "vulkaninfo",
            "bash",
            "zsh",
            "ls -la",
            "grep -rn",
            "rg -n",
            "sed -n",
            "awk ",
            "find .",
            "chmod +x",
            "ldd ",
            "otool -L",
            "nm -gU",
            "objdump -d",
            "/usr/local/bin",
            "~/.config/bpc",
            "$PATH",
            "LD_LIBRARY_PATH",
            "DYLD_LIBRARY_PATH",
            "Get-ChildItem",
            "Get-Content",
            "Remove-Item",
            "Select-String",
            "C:\\B-Plus",
            "E0308",
            "E0584",
        ] {
            assert!(text.contains(required), "missing terminal seed {required}");
        }
        assert_eq!(terminal_documents().len(), 8);
    }
}
