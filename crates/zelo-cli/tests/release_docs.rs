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

#[derive(Debug)]
struct PublishGraph {
    members: Vec<String>,
    edges: Vec<(String, String)>,
}

/// Read Cargo's normalized workspace graph, including inherited dependencies.
fn publish_graph(root: &Path) -> Result<PublishGraph, Box<dyn std::error::Error>> {
    let output = std::process::Command::new("cargo")
        .args([
            "metadata",
            "--no-deps",
            "--locked",
            "--offline",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(root.join("Cargo.toml"))
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let workspace_ids: Vec<String> = metadata["workspace_members"]
        .as_array()
        .ok_or("cargo metadata omitted workspace_members")?
        .iter()
        .map(|id| {
            id.as_str()
                .map(str::to_owned)
                .ok_or("invalid workspace member id")
        })
        .collect::<Result<_, _>>()?;
    let package_list = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata omitted packages")?;
    let packages: Vec<_> = package_list
        .iter()
        .filter(|package| {
            package["id"]
                .as_str()
                .is_some_and(|id| workspace_ids.iter().any(|member| member == id))
        })
        .collect();
    if packages.len() != workspace_ids.len() {
        return Err("incomplete Cargo workspace metadata".into());
    }
    let mut members = Vec::with_capacity(packages.len());
    let mut edges = Vec::new();
    for package in &packages {
        let name = package["name"]
            .as_str()
            .ok_or("workspace package has no name")?;
        members.push(name.to_owned());
    }
    for package in &packages {
        let depender = package["name"]
            .as_str()
            .ok_or("workspace package has no name")?;
        let dependencies = package["dependencies"]
            .as_array()
            .ok_or("workspace package has no dependencies array")?;
        for dependency in dependencies {
            let kind = dependency["kind"].as_str();
            if !matches!(kind, None | Some("build")) {
                continue;
            }
            // Cargo's name is the package name even when a dependency is renamed.
            let dep_name = dependency["name"]
                .as_str()
                .ok_or("dependency has no name")?;
            if members.iter().any(|member| member == dep_name) {
                edges.push((dep_name.to_owned(), depender.to_owned()));
            }
        }
    }
    Ok(PublishGraph { members, edges })
}

fn validate_publish_order(order: &[String], graph: &PublishGraph) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for name in order {
        if !seen.insert(name) {
            return Err(format!("duplicate workspace member {name}: {order:?}"));
        }
    }
    let required: std::collections::HashSet<_> = graph.members.iter().collect();
    let actual = seen;
    if actual != required {
        let missing: Vec<_> = required
            .difference(&actual)
            .map(|name| name.as_str())
            .collect();
        let extra: Vec<_> = actual
            .difference(&required)
            .map(|name| name.as_str())
            .collect();
        return Err(format!(
            "workspace membership differs; missing {missing:?}, extra {extra:?}"
        ));
    }
    let positions: std::collections::HashMap<_, _> = order
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index))
        .collect();
    for (dependency, depender) in &graph.edges {
        if positions[dependency.as_str()] >= positions[depender.as_str()] {
            return Err(format!(
                "{dependency} must publish before {depender}: {order:?}"
            ));
        }
    }
    Ok(())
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
                order.push(name);
            }
        }
    }
    Some(order)
}

#[test]
fn publish_order_respects_optional_workspace_dependencies() -> Result<(), Box<dyn std::error::Error>>
{
    let root = workspace_root();
    let graph = publish_graph(&root)?;
    // The facade's optional GPU dependency is the edge that broke the old
    // documented order (`facade → gpu`): it must be present in the graph.
    assert!(
        graph
            .edges
            .iter()
            .any(|(dep, crate_name)| dep == "zelo-gpu" && crate_name == "zelo"),
        "facade optional zelo-gpu dependency must be discovered: {:?}",
        graph.edges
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
        let validation = validate_publish_order(&order, &graph);
        assert!(validation.is_ok(), "{doc}: {:?}", validation.err());
    }
    Ok(())
}

#[path = "release_docs/order_tests.rs"]
mod order_tests;
