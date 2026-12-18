use std::path::Path;
use std::process::Command;

#[test]
fn generated_web_scaffold_surfaces_mount_and_module_load_failures()
-> Result<(), Box<dyn std::error::Error>> {
    let parent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("zelo-new-web-errors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&parent);
    let output = Command::new(env!("CARGO_BIN_EXE_zelo"))
        .args(["new", "demoapp", "--path"])
        .arg(&parent)
        .arg("--web")
        .output()?;
    assert!(
        output.status.success(),
        "zelo new --web failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let web_lib = std::fs::read_to_string(parent.join("demoapp/web/src/lib.rs"))?;
    assert!(
        web_lib.contains("Result<(), wasm_bindgen::JsValue>"),
        "wasm start exports a JS-compatible error result: {web_lib}"
    );
    assert!(
        web_lib.contains(".map_err(|error| wasm_bindgen::JsValue::from_str(&error))?"),
        "mount failures propagate to JavaScript: {web_lib}"
    );

    let html = std::fs::read_to_string(parent.join("demoapp/web/index.html"))?;
    assert!(
        html.contains("await import("),
        "module load is caught: {html}"
    );
    assert!(
        html.contains("await init()"),
        "start errors are caught: {html}"
    );
    assert!(html.contains("console.error("), "failure is logged: {html}");
    assert!(
        html.contains("setAttribute(\"role\", \"alert\")"),
        "failure is announced: {html}"
    );
    assert!(
        html.contains("document.body.replaceChildren(report)"),
        "failure is visible: {html}"
    );
    Ok(())
}
