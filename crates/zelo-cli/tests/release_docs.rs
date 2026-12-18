//! A15: release documentation matches the recorded verification matrix
//! and the publication order follows the actual package dependency graph
//! (including optional factory dependencies such as the facade's
//! optional `zelo-gpu` dependency).

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn read(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(std::fs::read_to_string(path)?)
}

#[test]
fn release_docs_match_platform_verification_matrix() -> Result<(), Box<dyn std::error::Error>> {
    let root = workspace_root();
    let readme = read(&root.join("README.md"))?;
    let readiness = read(&root.join("docs/1.0-READINESS.md"))?;

    // The readiness matrix records the web DPR, unmount and mirror-unmount
    // cells as PASS; the README must not keep claiming they are unverified.
    for marker in [
        "| Web DPR 1.5/2.0 emulation (step 10) | **PASS**",
        "| Web host-canvas unmount (step 11) | **PASS**",
    ] {
        assert!(
            readiness.contains(marker),
            "readiness matrix should still record: {marker}"
        );
    }
    assert!(
        !readme.contains("step 10 (DPR 1.5/2.0 emulation) and step 11 (host-app unmount teardown) are not verified"),
        "README contradicts the readiness matrix on web DPR/unmount"
    );
    assert!(
        !readme.contains("its browser steps not yet verified"),
        "README contradicts the readiness matrix on web a11y browser steps"
    );
    assert!(
        readme.contains("DPR 1.5/2.0") && readme.contains("unmount"),
        "README keeps the web verification details"
    );
    assert!(
        readme.contains("browser steps 13–15 passing")
            || readme.contains("browser steps 13-15 passing"),
        "README records the web a11y mirror verification"
    );
    assert!(
        readme.contains("screen-reader focus announcement on web remains NOT VERIFIED")
            || readme.contains("Screen-reader focus announcement on web remains NOT VERIFIED"),
        "README keeps the honest web screen-reader gap"
    );
    Ok(())
}

/// Dependencies of one workspace crate (direct, non-dev; optional included).
fn crate_dependencies(name: &str, manifest: &str, known: &[&str]) -> Vec<String> {
    let mut deps = Vec::new();
    let mut in_deps = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            let section = trimmed.trim_start_matches('[').trim_end_matches(']');
            in_deps = section == "dependencies";
            continue;
        }
        if !in_deps {
            continue;
        }
        let Some((key, rest)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim().split('.').next().unwrap_or_default();
        if key == name || !known.contains(&key) {
            continue;
        }
        // Workspace crates are declared inline (`key = { ... }`) or
        // `key.workspace = true`; both are direct package dependencies.
        if rest.trim_start().starts_with('{') || rest.trim().starts_with("workspace") {
            deps.push(key.to_owned());
        }
    }
    deps
}

/// Expands a documented order line like
/// `core → paint → cpu/platform → kit/harness → gpu → facade → web/cli`.
fn documented_order(text: &str) -> Option<Vec<String>> {
    let line = text.lines().find(|line| line.contains('→'))?;
    let mut order = Vec::new();
    for segment in line.split('→') {
        let segment = segment.trim().trim_start_matches('(');
        let segment = segment.split_whitespace().next().unwrap_or(segment);
        for part in segment.split('|') {
            for token in part.split('/') {
                let token = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
                if token.is_empty() {
                    continue;
                }
                let name = match token {
                    "core" => "zelo-core".to_owned(),
                    "paint" => "zelo-paint".to_owned(),
                    "cpu" => "zelo-cpu".to_owned(),
                    "platform" => "zelo-platform".to_owned(),
                    "kit" => "zelo-kit".to_owned(),
                    "harness" => "zelo-harness".to_owned(),
                    "gpu" => "zelo-gpu".to_owned(),
                    "facade" | "zelo" => "zelo".to_owned(),
                    "web" => "zelo-web".to_owned(),
                    "cli" => "zelo-cli".to_owned(),
                    other => other.to_owned(),
                };
                if !order.contains(&name) {
                    order.push(name);
                }
            }
        }
    }
    Some(order)
}

#[test]
fn publish_order_respects_optional_workspace_dependencies() -> Result<(), Box<dyn std::error::Error>>
{
    let root = workspace_root();
    let known = [
        "zelo-core",
        "zelo-paint",
        "zelo-cpu",
        "zelo-platform",
        "zelo-kit",
        "zelo-harness",
        "zelo-gpu",
        "zelo",
        "zelo-web",
        "zelo-cli",
    ];
    let crates_dir = root.join("crates");
    let mut edges: Vec<(String, String)> = Vec::new();
    for entry in std::fs::read_dir(&crates_dir)? {
        let entry = entry?;
        let dir = entry.path();
        let manifest_path = dir.join("Cargo.toml");
        if !manifest_path.exists() {
            continue;
        }
        let Some(crate_name) = dir.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !known.contains(&crate_name) {
            continue;
        }
        let manifest = read(&manifest_path)?;
        for dep in crate_dependencies(crate_name, &manifest, &known) {
            edges.push((dep, crate_name.to_owned()));
        }
    }
    // The facade's optional GPU dependency is the edge that broke the old
    // documented order (`facade → gpu`): it must be present in the graph.
    assert!(
        edges
            .iter()
            .any(|(dep, crate_name)| dep == "zelo-gpu" && crate_name == "zelo"),
        "facade optional zelo-gpu dependency must be discovered: {edges:?}"
    );

    for doc in ["docs/PUBLISH.md", "docs/RELEASE.md"] {
        let text = read(&root.join(doc))?;
        let order = documented_order(&text);
        assert!(
            order.is_some(),
            "{doc}: no documented publish order line found"
        );
        let Some(order) = order else {
            continue;
        };
        assert!(
            order.len() >= 8 && order.contains(&"zelo-gpu".to_owned()),
            "{doc}: documented order incomplete: {order:?}"
        );
        for (dep, crate_name) in &edges {
            let dep_pos = order.iter().position(|name| name == dep);
            let crate_pos = order.iter().position(|name| name == crate_name);
            if let (Some(dep_pos), Some(crate_pos)) = (dep_pos, crate_pos) {
                assert!(
                    dep_pos < crate_pos,
                    "{doc}: {dep} must publish before {crate_name}: {order:?}"
                );
            }
        }
        let gpu = order.iter().position(|name| name == "zelo-gpu");
        let facade = order.iter().position(|name| name == "zelo");
        assert!(
            gpu.is_some() && facade.is_some() && gpu < facade,
            "{doc}: zelo-gpu must precede zelo: {order:?}"
        );
    }
    Ok(())
}
