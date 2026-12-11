//! Phase 5 review regression: at 1.5 DPR the catalog Overview
//! "Full name" field collapsed from 34 logical px to 17.9 px and
//! clipped its placeholder, because the helper text
//! "As it appears on invoices." sat exactly on its column width
//! and wrapped at 1.5x (physical width ~0.01px over the break
//! width), exposing a stale flex-column height. The fix is the
//! 0.05 physical px fractional-DPR line-break slack in
//! `zelo-cpu`'s `build_layout` (see `docs/TYPOGRAPHY.md`); this
//! test proves the real catalog field at 1.0/1.5/2.0.

use zelo::app::Runtime;
use zelo::catalog::{Catalog, PageId};
use zelo_core::{SemanticRole, Size};
use zelo_harness::Agent;

#[test]
fn full_name_field_keeps_full_height_at_every_dpr() -> Result<(), Box<dyn std::error::Error>> {
    for scale in [1.0_f32, 1.5, 2.0] {
        let mut agent = Agent::new(
            Runtime::new(
                Catalog::with_page(PageId::Overview, true),
                Size::new(800.0, 800.0),
            ),
            scale,
        );
        agent.wait_until_quiescent(120)?;

        let mut field = None;
        let mut helper = None;
        let mut next_field_top = f32::MAX;
        for (_, node) in agent.arena().iter() {
            if node.role == SemanticRole::TextInput && node.label.as_deref() == Some("Full name") {
                field = Some(node.bounds);
            }
            if node.text.as_deref() == Some("As it appears on invoices.") {
                helper = Some(node.bounds);
            }
            if node.role == SemanticRole::TextInput && node.label.as_deref() == Some("Email") {
                next_field_top = node.bounds.y;
            }
        }
        let field = field.ok_or("Full name TextInput node")?;
        let helper = helper.ok_or("helper text node")?;

        assert!(
            (field.height - 34.0).abs() < 0.01,
            "at {scale}x the Full name field must keep its full 34px height, got {}",
            field.height
        );
        assert!(
            helper.y >= field.y + field.height - 0.01,
            "at {scale}x the helper must sit below the field, not overlap it: \
             helper y={}, field bottom={}",
            helper.y,
            field.y + field.height
        );
        assert!(
            helper.height < 20.0,
            "at {scale}x the helper stays one line (~16.1px), got {}",
            helper.height
        );
        assert!(
            next_field_top > field.y + field.height,
            "at {scale}x the next field (Email) starts below Full name: \
             next top={next_field_top}, field bottom={}",
            field.y + field.height
        );
    }
    Ok(())
}
