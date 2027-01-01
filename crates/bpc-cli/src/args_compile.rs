use crate::args::{Backend, Command, Target};

pub fn compile_command<I>(iter: &mut I, build: bool) -> Result<Command, String>
where
    I: Iterator<Item = String>,
{
    let mut path: Option<String> = None;
    let mut target: Option<Target> = None;
    let mut output: Option<String> = None;
    let mut backend: Option<Backend> = None;
    let mut release = false;
    let mut profile = false;
    let mut freestanding = false;
    let mut opt_report = false;
    let mut dry_run = false;
    let mut free = crate::args_free::FreeOptions::default();
    while let Some(arg) = iter.next() {
        if let Some(value) = arg.strip_prefix("--backend=") {
            backend = Some(Backend::parse(value)?);
            continue;
        }
        if let Some(value) = arg.strip_prefix("--base=") {
            free.base = Some(crate::args_free::parse_base(value)?);
            continue;
        }
        if let Some(value) = arg.strip_prefix("--entry=") {
            free.entry = Some(crate::args_free::parse_entry(value)?);
            continue;
        }
        match arg.as_str() {
            "--backend" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--backend`".to_owned())?;
                backend = Some(Backend::parse(&value)?);
            }
            "--release" => release = true,
            "--profile" => profile = true,
            "--auto-tune" => crate::pipeline_policy::set_auto_tune(true),
            "--harvest" => crate::pipeline_policy::set_harvest(true),
            "--freestanding" => freestanding = true,
            "--opt-report" => opt_report = true,
            "--dry-run" => dry_run = true,
            "--flat" => free.flat = true,
            "--base" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--base`".to_owned())?;
                free.base = Some(crate::args_free::parse_base(&value)?);
            }
            "--entry" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--entry`".to_owned())?;
                free.entry = Some(crate::args_free::parse_entry(&value)?);
            }
            "--target" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--target`".to_owned())?;
                target = Some(Target::parse(&value)?);
            }
            "-o" | "--output" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "missing value for `--output`".to_owned())?;
                output = Some(value);
            }
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other => {
                if path.is_some() {
                    return Err(format!("unexpected argument `{other}`"));
                }
                path = Some(other.to_owned());
            }
        }
    }
    let path = path.ok_or_else(|| "missing source file path".to_owned())?;
    if dry_run {
        return Ok(Command::DryRun(path));
    }
    let spec = CompileSpec {
        path,
        target,
        output,
        backend,
        release,
        profile,
        toggles: CompileToggles {
            freestanding,
            opt_report,
        },
        free,
    };
    finish_compile(spec, build)
}

struct CompileToggles {
    freestanding: bool,
    opt_report: bool,
}

struct CompileSpec {
    path: String,
    target: Option<Target>,
    output: Option<String>,
    backend: Option<Backend>,
    release: bool,
    profile: bool,
    toggles: CompileToggles,
    free: crate::args_free::FreeOptions,
}

fn finish_compile(spec: CompileSpec, build: bool) -> Result<Command, String> {
    let CompileSpec {
        path,
        mut target,
        output,
        backend,
        release,
        profile,
        toggles: CompileToggles {
            freestanding,
            opt_report,
        },
        free,
    } = spec;
    let free_flags = free.flat || free.base.is_some() || free.entry.is_some();
    if freestanding && matches!(target, Some(Target::Windows | Target::Linux)) {
        return Err("`--freestanding` conflicts with an OS target".to_owned());
    }
    if free_flags && !(freestanding || matches!(target, Some(Target::X86_64None))) {
        return Err(
            "`--flat`, `--base` and `--entry` require `--freestanding` or `--target x86_64-none`"
                .to_owned(),
        );
    }
    let freestanding = if freestanding || matches!(target, Some(Target::X86_64None)) {
        target = Some(Target::X86_64None);
        Some(free)
    } else {
        None
    };
    if build {
        Ok(Command::Build {
            path,
            target,
            output,
            backend,
            release,
            profile,
            freestanding,
            opt_report,
        })
    } else {
        Ok(Command::Run {
            path,
            target,
            output,
            backend,
            release,
            profile,
            freestanding,
            opt_report,
        })
    }
}
