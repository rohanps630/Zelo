//! Release requirements for generated consumers and public API changes.

#[test]
fn msrv_provisions_generated_consumer_tools() {
    let ci = include_str!("../../../.github/workflows/ci.yml");
    for job in ["check", "msrv"] {
        let section = ci
            .split(&format!("\n  {job}:\n"))
            .nth(1)
            .unwrap_or_default();
        let setup = section
            .split("Swatinem/rust-cache")
            .next()
            .unwrap_or_default();
        assert!(
            setup.contains("components: rustfmt, clippy"),
            "{job} requires consumer tools"
        );
        assert!(
            setup.contains("targets: wasm32-unknown-unknown"),
            "{job} requires WASM before workspace tests"
        );
    }
}

#[test]
fn benchmark_break_has_migration_note() {
    let changes = include_str!("../../../CHANGELOG.md");
    let unreleased = changes
        .split("## Unreleased")
        .nth(1)
        .unwrap_or_default()
        .split("\n## ")
        .next()
        .unwrap_or_default();
    assert!(unreleased.contains("Result<BenchReport, HarnessError>"));
    assert!(unreleased.contains("bench_app(factory, &options)?"));
    // The changelog note is only useful if the guide users actually read
    // carries the same break and the one-line migration.
    let migrating = include_str!("../../../docs/MIGRATING.md");
    assert!(
        migrating.contains("Result<BenchReport, HarnessError>"),
        "docs/MIGRATING.md must document the fallible bench_app"
    );
    assert!(
        migrating.contains("bench_app(factory, &options)?"),
        "docs/MIGRATING.md must show the `?` migration"
    );
}
