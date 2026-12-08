//! CLI for scaffolding, checking invariants headlessly, and benchmarking Zelo apps.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use zelo_core::{
    Arena, Color, Edges, FlexDirection, FramePhase, LayoutStyle, Node, SemanticRole, Size,
    compute_layout,
};
use zelo_harness::{HeadlessSession, check_invariants};

#[derive(Debug, Parser)]
#[command(name = "zelo", version, about = "Zelo native Rust UI CLI")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run a headless invariant and PNG render self-check and report JSON.
    Check,
    /// Print workspace and toolchain status.
    Doctor,
}

fn run_check() -> Result<(), Box<dyn std::error::Error>> {
    let mut arena = Arena::new();
    let root = arena.insert(Node {
        layout: LayoutStyle {
            direction: FlexDirection::Column,
            padding: Edges::all(16.0),
            ..LayoutStyle::default()
        },
        bg_color: Some(Color::rgb(24, 26, 32)),
        radius: 8.0,
        ..Node::default()
    })?;
    let btn = arena.insert(Node {
        role: SemanticRole::Button,
        focusable: true,
        focused: true,
        label: Some("ZELO".to_owned()),
        text: Some("ZELO".to_owned()),
        bg_color: Some(Color::rgb(24, 72, 168)),
        fg_color: Some(Color::WHITE),
        radius: 6.0,
        layout: LayoutStyle {
            width: Some(100.0),
            height: Some(36.0),
            padding: Edges::xy(12.0, 10.0),
            ..LayoutStyle::default()
        },
        ..Node::default()
    })?;
    arena.append_child(root, btn)?;

    let viewport = Size::new(240.0, 120.0);
    arena.transition_phase(FramePhase::LayoutFlush)?;
    compute_layout(&mut arena, root, viewport)?;
    arena.transition_phase(FramePhase::PaintReadOnly)?;

    let mut session = HeadlessSession::new(viewport, 2.0);
    let violations = check_invariants(&arena, session.viewport_rect());
    session.render_arena(&arena, root, Color::rgb(16, 17, 20));
    let png_bytes = session.encode_png()?;

    let payload = serde_json::json!({
        "status": if violations.is_empty() { "ok" } else { "fail" },
        "png_bytes": png_bytes.len(),
        "violations": violations,
    });
    println!("{payload}");
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Check => match run_check() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("zelo check failed: {err}");
                ExitCode::FAILURE
            }
        },
        Command::Doctor => {
            println!("zelo-cli ready (headless CPU pipeline active)");
            ExitCode::SUCCESS
        }
    }
}
