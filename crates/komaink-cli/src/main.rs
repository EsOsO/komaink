mod args;
mod benchmark;
mod config;

use std::path::Path;
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Parser;
use indicatif::{HumanBytes, MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};
use komaink_core::archive::VolumeSource;
use komaink_core::discover::{discover, DiscoveredVolume};
use komaink_core::job::{
    convert_volume, output_collisions, plan_volume, preview_page, ConvertOptions, Event,
    PlannedVolume, VolumeReport, VolumeStatus,
};
use komaink_core::steps::{step_info, step_infos};
use serde::Serialize;

use args::{Cli, Command, ConfigCmd, ConvertArgs, PreviewArgs, ProfilesCmd, StepsCmd};
use config::{resolve_options, user_config_path, Config, EXAMPLE_CONFIG};

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_logging(cli.verbose, cli.quiet);
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn init_logging(verbose: u8, quiet: bool) {
    let level = match (quiet, verbose) {
        (true, _) => "error",
        (false, 0) => "warn",
        (false, 1) => "info",
        _ => "debug",
    };
    let filter = tracing_subscriber::EnvFilter::try_from_env("KOMAINK_LOG").unwrap_or_else(|_| {
        let default_filter = format!("komaink={level},komaink_core={level}");
        let default_filter = if quiet {
            default_filter
        } else {
            format!("komaink_core::steps::upscale_ai=info,{default_filter}")
        };
        tracing_subscriber::EnvFilter::new(default_filter)
    });
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .without_time()
        .init();
}

fn run(cli: Cli) -> Result<ExitCode> {
    let (cfg, registry) = Config::load(cli.config.as_deref(), !cli.no_user_config)?;
    match cli.command {
        Command::Convert(args) => convert(&cfg, &registry, args, cli.quiet),
        Command::Preview(args) => preview(&cfg, &registry, args),
        Command::Benchmark(args) => benchmark::run(&cfg, &registry, args),
        Command::Profiles { cmd } => {
            match cmd {
                ProfilesCmd::List => {
                    println!(
                        "{:<28} {:<34} {:>11} {:<6} {:>6}",
                        "ID", "NAME", "RESOLUTION", "COLOR", "LEVELS"
                    );
                    for p in registry.iter() {
                        println!(
                            "{:<28} {:<34} {:>11} {:<6} {:>6}",
                            p.id,
                            p.name,
                            format!("{}x{}", p.width, p.height),
                            if p.color { "yes" } else { "no" },
                            p.gray_levels
                        );
                    }
                }
                ProfilesCmd::Show { id } => {
                    let p = registry.get(&id)?;
                    print!("{}", profile_toml(p)?);
                    if cfg.pipeline.is_some() {
                        println!(
                            "\n# Note: the [pipeline] in your configuration replaces this profile pipeline."
                        );
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Steps { cmd } => {
            match cmd {
                StepsCmd::List => {
                    for s in step_infos() {
                        println!("{:<10} {}", s.name, s.summary);
                    }
                }
                StepsCmd::Show { name } => {
                    let Some(s) = step_info(&name) else {
                        bail!("unknown step '{name}' (see `komaink steps list`)");
                    };
                    println!("{} - {}", s.name, s.summary);
                    println!(
                        "\nGeometry-changing: {}\n\nParameters:",
                        if s.geometry { "yes" } else { "no" }
                    );
                    println!("  {:<12} {:<16} DESCRIPTION", "NAME", "DEFAULT");
                    println!(
                        "  {:<12} {:<16} set to false to skip the step",
                        "enabled", "true"
                    );
                    for p in s.params {
                        println!("  {:<12} {:<16} {}", p.name, p.default, p.help);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Config { cmd } => {
            match cmd {
                ConfigCmd::Path => match user_config_path() {
                    Some(p) => println!("{}", p.display()),
                    None => bail!("cannot determine the configuration directory"),
                },
                ConfigCmd::Init { path, force } => {
                    let path = path
                        .or_else(user_config_path)
                        .context("cannot determine the configuration directory")?;
                    if path.exists() && !force {
                        bail!(
                            "{} already exists (use --force to overwrite)",
                            path.display()
                        );
                    }
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    std::fs::write(&path, EXAMPLE_CONFIG)?;
                    println!("wrote {}", path.display());
                }
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

#[derive(Serialize)]
struct RunReport<'a> {
    profile: &'a str,
    pipeline: String,
    volumes: &'a [VolumeReport],
}

fn convert(
    cfg: &Config,
    registry: &komaink_core::profile::ProfileRegistry,
    args: ConvertArgs,
    quiet: bool,
) -> Result<ExitCode> {
    let mut opts = resolve_options(cfg, registry, &args.process)?;
    if args.koreader {
        opts.koreader = true;
    }
    if args.no_koreader {
        opts.koreader = false;
    }
    if args.naming.is_some() {
        opts.naming = args.naming.clone();
    }
    opts.force = args.force;
    if let Some(n) = args.jobs {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n.max(1))
            .build_global()
            .context("configuring worker threads")?;
    }

    let mut volumes: Vec<DiscoveredVolume> = Vec::new();
    for input in &args.inputs {
        let found = discover(input)?;
        if found.is_empty() {
            tracing::warn!("{}: no volumes found", input.display());
        }
        volumes.extend(found);
    }
    if volumes.is_empty() {
        bail!("no volumes to convert");
    }
    let plans = volumes
        .iter()
        .map(|v| plan_volume(v, &args.output, &opts))
        .collect::<komaink_core::Result<Vec<_>>>()?;
    let collisions = output_collisions(&plans);
    if !collisions.is_empty() {
        let mut msg = String::from("several volumes would be written to the same file:");
        for (out, inputs) in collisions.iter().take(5) {
            msg.push_str(&format!(
                "\n  {} <- {} volumes",
                out.display(),
                inputs.len()
            ));
            for i in inputs.iter().take(3) {
                msg.push_str(&format!("\n      {}", i.display()));
            }
        }
        if collisions.len() > 5 {
            msg.push_str(&format!("\n  ... and {} more", collisions.len() - 5));
        }
        msg.push_str("\nhint: add {number} or {stem} to --naming");
        bail!(msg);
    }

    if args.dry_run {
        print_dry_run(&opts, &plans)?;
        return Ok(ExitCode::SUCCESS);
    }

    let multi = MultiProgress::with_draw_target(if quiet {
        ProgressDrawTarget::hidden()
    } else {
        ProgressDrawTarget::stderr()
    });
    let overall = multi.add(ProgressBar::new(plans.len() as u64));
    overall.set_style(
        ProgressStyle::with_template(
            "{prefix:>10.bold} [{bar:30.cyan/blue}] {pos}/{len} volumes {percent}% elapsed {elapsed_precise} ETA {eta_precise}",
        )
        .unwrap()
        .progress_chars("=> "),
    );
    overall.set_prefix("Total");
    overall.enable_steady_tick(Duration::from_millis(200));
    let page_style = ProgressStyle::with_template(
        "{prefix:>10.bold} [{bar:30.green/white}] {pos}/{len} pages {percent}% elapsed {elapsed_precise} ETA {eta_precise} {wide_msg}",
    )
    .unwrap()
    .progress_chars("=> ");

    let mut reports = Vec::with_capacity(plans.len());
    for plan in &plans {
        let bar = multi.insert_before(&overall, ProgressBar::new(0));
        bar.set_style(page_style.clone());
        bar.set_prefix("Pages");
        bar.set_message(plan.source.stem());
        bar.enable_steady_tick(Duration::from_millis(200));
        let finished: Mutex<Option<String>> = Mutex::new(None);
        let on_event = |e: Event| match e {
            Event::VolumeStarted { pages, .. } => bar.set_length(pages as u64),
            Event::PageProcessed => bar.inc(1),
            Event::VolumeFinished(r) => {
                *finished.lock().unwrap() = Some(describe(r));
            }
        };
        let report = convert_volume(plan, &opts, &on_event);
        bar.finish_and_clear();
        multi.remove(&bar);
        if let Some(line) = finished.into_inner().unwrap() {
            if !quiet || report.status == VolumeStatus::Failed {
                multi.suspend(|| eprintln!("{line}"));
            }
        }
        overall.inc(1);
        reports.push(report);
    }
    overall.finish_and_clear();

    let count = |s| reports.iter().filter(|r| r.status == s).count();
    let (converted, skipped, failed) = (
        count(VolumeStatus::Converted),
        count(VolumeStatus::Skipped),
        count(VolumeStatus::Failed),
    );
    let converted_reports = reports
        .iter()
        .filter(|r| r.status == VolumeStatus::Converted);
    let (bytes_in, bytes_out) =
        converted_reports.fold((0, 0), |(a, b), r| (a + r.bytes_in, b + r.bytes_out));
    if !quiet {
        eprintln!(
            "\nDone: {converted} converted, {skipped} skipped, {failed} failed. Size: {} -> {}{}",
            HumanBytes(bytes_in),
            HumanBytes(bytes_out),
            ratio(bytes_in, bytes_out)
        );
    }
    if let Some(path) = &args.report {
        let report = RunReport {
            profile: &opts.profile.id,
            pipeline: opts.pipeline.summary(),
            volumes: &reports,
        };
        write_json(path, &report)?;
    }
    Ok(if failed > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn print_dry_run(opts: &ConvertOptions, plans: &[PlannedVolume]) -> Result<()> {
    println!(
        "Profile:  {} ({}x{}, {})",
        opts.profile.name,
        opts.profile.width,
        opts.profile.height,
        if opts.profile.color {
            "color"
        } else {
            "grayscale"
        }
    );
    println!("Pipeline: {}", opts.pipeline.summary());
    println!();
    for plan in plans {
        let pages = plan.source.page_names().map(|p| p.len()).unwrap_or(0);
        let action = if plan.up_to_date {
            "skip (up to date)"
        } else {
            "convert"
        };
        println!(
            "{action:<18} {} ({pages} pages)\n{:<18} -> {}",
            plan.source.path.display(),
            "",
            plan.output.display()
        );
    }
    println!("\nEffective pipeline:\n{}", opts.pipeline.to_toml()?);
    Ok(())
}

/// A profile as a `[profiles.<id>]` table that can be pasted into the config file.
fn profile_toml(p: &komaink_core::profile::Profile) -> Result<String> {
    let mut t = toml::Table::new();
    t.insert("name".into(), p.name.clone().into());
    t.insert("width".into(), i64::from(p.width).into());
    t.insert("height".into(), i64::from(p.height).into());
    t.insert("color".into(), p.color.into());
    t.insert("gray_levels".into(), i64::from(p.gray_levels).into());
    t.insert(
        "pipeline".into(),
        toml::Value::try_from(p.effective_pipeline())?,
    );
    let mut profiles = toml::Table::new();
    profiles.insert(p.id.clone(), t.into());
    let mut root = toml::Table::new();
    root.insert("profiles".into(), profiles.into());
    Ok(toml::to_string_pretty(&root)?)
}

fn ratio(bytes_in: u64, bytes_out: u64) -> String {
    if bytes_in == 0 {
        return String::new();
    }
    format!(
        " ({:+.1}%)",
        (bytes_out as f64 / bytes_in as f64 - 1.0) * 100.0
    )
}

fn describe(r: &VolumeReport) -> String {
    let name = r
        .input
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match r.status {
        VolumeStatus::Skipped => {
            format!("  skipped    {name} (up to date: {})", r.output.display())
        }
        VolumeStatus::Failed => format!(
            "  FAILED     {name}: {}",
            r.error.as_deref().unwrap_or("unknown error")
        ),
        VolumeStatus::Converted => {
            let mut s = format!(
                "  converted  {name}: {} -> {} pages, {} -> {}{} in {:.1}s",
                r.pages_in,
                r.pages_out,
                HumanBytes(r.bytes_in),
                HumanBytes(r.bytes_out),
                ratio(r.bytes_in, r.bytes_out),
                r.millis as f64 / 1000.0
            );
            if !r.skipped_pages.is_empty() {
                s.push_str(&format!(
                    " ({} unreadable pages skipped)",
                    r.skipped_pages.len()
                ));
            }
            s
        }
    }
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let json = serde_json::to_string_pretty(value)?;
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))
}

fn preview(
    cfg: &Config,
    registry: &komaink_core::profile::ProfileRegistry,
    args: PreviewArgs,
) -> Result<ExitCode> {
    let opts = resolve_options(cfg, registry, &args.process)?;
    let source = match discover(&args.input)?.into_iter().next() {
        Some(v) => v.source,
        None if args.input.is_dir() => VolumeSource::directory(&args.input),
        None => bail!("{}: no volume found", args.input.display()),
    };
    let images = preview_page(&source, args.page, &opts)?;
    let stem = args.output.with_extension("");
    for (i, img) in images.iter().enumerate() {
        let base = if i == 0 {
            stem.clone()
        } else {
            stem.with_file_name(format!(
                "{}-{}",
                stem.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                i + 1
            ))
        };
        let path = base.with_extension(img.ext);
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, &img.bytes).with_context(|| format!("writing {}", path.display()))?;
        println!(
            "{} ({}x{}, {})",
            path.display(),
            img.width,
            img.height,
            HumanBytes(img.bytes.len() as u64)
        );
    }
    Ok(ExitCode::SUCCESS)
}
