use super::*;

#[test]
fn publish_order_rejects_omitted_workspace_member() -> Result<(), Box<dyn std::error::Error>> {
    let root = workspace_root();
    let graph = publish_graph(&root)?;
    let mut order =
        documented_order(&read(&root.join("docs/PUBLISH.md"))?).ok_or("missing order")?;
    validate_publish_order(&order, &graph)?;
    order.retain(|name| name != "zelo-cli");
    assert!(
        validate_publish_order(&order, &graph).is_err_and(|error| error.contains("zelo-cli")),
        "an omitted workspace member must be reported"
    );
    Ok(())
}

#[test]
fn publish_order_rejects_inverted_workspace_true_dependency()
-> Result<(), Box<dyn std::error::Error>> {
    let root = workspace_root();
    let graph = publish_graph(&root)?;
    let mut order =
        documented_order(&read(&root.join("docs/PUBLISH.md"))?).ok_or("missing order")?;
    validate_publish_order(&order, &graph)?;
    let core = order
        .iter()
        .position(|name| name == "zelo-core")
        .ok_or("missing zelo-core")?;
    let paint = order
        .iter()
        .position(|name| name == "zelo-paint")
        .ok_or("missing zelo-paint")?;
    order.swap(core, paint);
    assert!(
        graph
            .edges
            .iter()
            .any(|(dep, depender)| dep == "zelo-core" && depender == "zelo-paint"),
        "zelo-paint's `zelo-core.workspace = true` edge must be discovered"
    );
    assert!(
        validate_publish_order(&order, &graph)
            .is_err_and(|error| error.contains("zelo-core must publish before zelo-paint")),
        "inverting the dotted workspace dependency must be rejected"
    );
    Ok(())
}

#[test]
fn publish_order_rejects_duplicates_and_unknown_members() -> Result<(), Box<dyn std::error::Error>>
{
    let graph = publish_graph(&workspace_root())?;
    let text = read(&workspace_root().join("docs/PUBLISH.md"))?;
    for (suffix, reason) in [("cli", "duplicate"), ("unexpected", "extra")] {
        let order = documented_order(&text.replacen("web/cli", &format!("web/cli/{suffix}"), 1))
            .ok_or("missing order")?;
        assert!(validate_publish_order(&order, &graph).is_err_and(|error| error.contains(reason)));
    }
    Ok(())
}
