//! Audit regression tests (core): font-family/spans layout, overflow hit-testing,
//! gained text, topmost-dialog focus scope, duplicate keys, depth reporting.

use zelo::core::FontWeight;
use zelo::prelude::*;

fn frame<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let s = rt.viewport();
    let k = rt.scale_factor();
    rt.frame_with_dt(
        (s.width * k).round() as u32,
        (s.height * k).round() as u32,
        1.0 / 60.0,
    );
}

fn by_label<'a>(arena: &'a Arena, label: &str) -> Option<(NodeId, &'a Node)> {
    arena
        .iter()
        .find(|(_, n)| n.label.as_deref() == Some(label))
}

fn center(arena: &Arena, label: &str) -> Point {
    let b = by_label(arena, label)
        .map(|(_, n)| n.bounds)
        .unwrap_or(Rect::ZERO);
    Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0)
}

fn tab<A: App, R: RenderBackend>(rt: &mut Runtime<A, R>) {
    let _ = rt.handle_app_event(AppEvent::KeyDown {
        key: KeyChord::with_modifiers(Key::Tab, Modifiers::NONE),
    });
    frame(rt);
}

// ---------- E1: font family change must re-measure ----------
struct Fam {
    mono: bool,
}
impl App for Fam {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let family = if self.mono {
            FontFamily::Monospace
        } else {
            FontFamily::Sans
        };
        col().w(600.0).h(200.0).child(
            row().align(AlignItems::Start).child(
                text("iiiiiiiiiiii")
                    .key("t")
                    .text_wrap(false)
                    .font_family(family),
            ),
        )
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn e1_font_family_change_relayouts() {
    let mut toggled = Runtime::new(Fam { mono: false }, Size::new(600.0, 200.0));
    frame(&mut toggled);
    let before = by_label(toggled.arena(), "iiiiiiiiiiii").map(|(_, n)| n.bounds.width);
    toggled.app_mut().mono = true;
    toggled.rebuild();
    frame(&mut toggled);
    let after = by_label(toggled.arena(), "iiiiiiiiiiii").map(|(_, n)| n.bounds.width);
    let mut fresh = Runtime::new(Fam { mono: true }, Size::new(600.0, 200.0));
    frame(&mut fresh);
    let expected = by_label(fresh.arena(), "iiiiiiiiiiii").map(|(_, n)| n.bounds.width);
    println!(
        "E1 sans width={before:?} after-toggle-to-mono width={after:?} fresh-mono width={expected:?}"
    );
    assert_eq!(after, expected, "font family change left stale geometry");
}

// ---------- E1b: bold spans must be measured ----------
// Smoke test only: the bundled Inter is Regular-only, so widths can agree
// even if a span is dropped. The falsifiable oracle lives in `zelo-cpu`
// (`text::tests_span::span_weight_changes_the_shaped_layout`).
struct Spans {
    mode: u8,
}
impl App for Spans {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let t = text("Measure me please").key("t").text_wrap(false);
        let t = match self.mode {
            0 => t,
            1 => t.span(TextSpan::new(0, 17).weight(FontWeight::Bold)),
            _ => t.font_weight(FontWeight::Bold),
        };
        col()
            .w(600.0)
            .h(100.0)
            .child(row().align(AlignItems::Start).child(t))
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn e1b_bold_span_is_measured() {
    let width = |mode| {
        let mut rt = Runtime::new(Spans { mode }, Size::new(600.0, 100.0));
        frame(&mut rt);
        by_label(rt.arena(), "Measure me please").map(|(_, n)| n.bounds.width)
    };
    let (regular, span_bold, node_bold) = (width(0), width(1), width(2));
    println!("E1b regular={regular:?} all-bold-span={span_bold:?} node-bold={node_bold:?}");
    assert_eq!(span_bold, node_bold, "bold span measured as regular");
}

// ---------- E2: visible overflow hit testing ----------
#[derive(Default)]
struct Log {
    events: Vec<String>,
}
struct Overflow {
    log: Log,
}
impl App for Overflow {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(300.0).child(
            El::new().key("parent").w(100.0).h(100.0).child(
                El::button("Out")
                    .key("out")
                    .at(150.0, 150.0)
                    .w(60.0)
                    .h(30.0),
            ),
        )
    }
    fn on_event(&mut self, e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        if let AppEvent::Activate { label, .. } = e {
            self.log.events.push(format!("activate {label:?}"));
        }
        Update::None
    }
}

#[test]
fn e2_overflow_visible_child_is_hittable() {
    let mut rt = Runtime::new(
        Overflow {
            log: Log::default(),
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    let p = center(rt.arena(), "Out");
    let painted = by_label(rt.arena(), "Out").map(|(_, n)| n.bounds);
    let hit = zelo::core::hit_interactive_key(rt.arena(), p);
    let _ = rt.handle_app_event(AppEvent::PointerDown {
        button: PointerButton::Primary,
        position: p,
    });
    let _ = rt.handle_app_event(AppEvent::PointerUp {
        button: PointerButton::Primary,
        position: p,
    });
    println!(
        "E2 painted bounds={painted:?} hit={hit:?} events={:?}",
        rt.app().log.events
    );
    assert!(
        hit.is_some(),
        "a visible, painted control outside its parent's box cannot be hit"
    );
}

// ---------- E4: a node that gains text must be measured ----------
struct Gain {
    has: bool,
}
impl App for Gain {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let t = if self.has {
            text("Hello world").key("t")
        } else {
            El::new().key("t")
        };
        col()
            .w(400.0)
            .h(100.0)
            .child(row().align(AlignItems::Start).child(t))
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn e4_node_that_gains_text_is_measured() {
    let mut rt = Runtime::new(Gain { has: false }, Size::new(400.0, 100.0));
    frame(&mut rt);
    rt.app_mut().has = true;
    rt.rebuild();
    frame(&mut rt);
    let got = by_label(rt.arena(), "Hello world").map(|(_, n)| (n.bounds.width, n.bounds.height));
    let mut fresh = Runtime::new(Gain { has: true }, Size::new(400.0, 100.0));
    frame(&mut fresh);
    let want =
        by_label(fresh.arena(), "Hello world").map(|(_, n)| (n.bounds.width, n.bounds.height));
    println!("E4 gained-text bounds={got:?} fresh bounds={want:?}");
    assert_eq!(
        got, want,
        "text added to an existing node is never measured"
    );
}

// ---------- E5: focus scope must be the topmost modal ----------
struct Dialogs;
impl App for Dialogs {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(400.0).h(400.0).children([
            El::new()
                .role(SemanticRole::Dialog)
                .key("under")
                .child(El::button("UnderBtn").key("u")),
            El::new()
                .role(SemanticRole::Dialog)
                .key("top")
                .child(El::button("TopBtn").key("t")),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn e5_tab_traps_in_topmost_dialog() {
    let mut rt = Runtime::new(Dialogs, Size::new(400.0, 400.0));
    frame(&mut rt);
    let mut seen = Vec::new();
    for _ in 0..3 {
        tab(&mut rt);
        seen.push(rt.focused_label());
    }
    println!("E5 focus after Tab x3: {seen:?}");
    assert!(
        seen.iter().all(|l| l.as_deref() == Some("TopBtn")),
        "Tab trapped in an underlying dialog"
    );
}

// ---------- E6: duplicate keys ----------
struct Dup;
impl App for Dup {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(300.0).children([
            El::button("A").key("dup"),
            El::button("B").key("dup"),
            El::button("C").key("c"),
        ])
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn e6_duplicate_keys_are_rejected_or_stable() {
    let mut rt = Runtime::new(Dup, Size::new(300.0, 300.0));
    frame(&mut rt);
    tab(&mut rt);
    tab(&mut rt);
    let focused_before = rt.focused_label();
    let mut churn = Vec::new();
    for _ in 0..3 {
        rt.rebuild();
        frame(&mut rt);
        churn.push(rt.last_reconcile_stats());
    }
    let focused_after = rt.focused_label();
    println!(
        "E6 focus before={focused_before:?} after unchanged rebuilds={focused_after:?} stats={churn:?} last_error={:?}",
        rt.last_error()
    );
    assert_eq!(
        focused_before, focused_after,
        "focus migrated between duplicate-keyed siblings"
    );
    assert!(
        churn.iter().all(|s| s.inserted == 0),
        "unchanged view re-mounts nodes every rebuild"
    );
}

// ---------- E7: positional identity (documented semantics; see T10d) ----------
// Original appendix test (cannot hold under documented positional identity):
// fn e7_unkeyed_insertion_moves_focus_to_another_item() { /* focus B, insert
//    "New" at front, assert focus still "B" — under NodeKey::child(parent,
//    index) identity the focused slot now holds "A". Split per T10d. */ }
struct List {
    items: Vec<&'static str>,
    keyed: bool,
}
impl App for List {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        col().w(300.0).h(300.0).children(self.items.iter().map(|s| {
            let b = El::button(*s);
            if self.keyed { b.key(*s) } else { b }
        }))
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn e7a_keyed_list_insertion_keeps_focus_on_the_same_item() {
    let mut rt = Runtime::new(
        List {
            items: vec!["A", "B"],
            keyed: true,
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    tab(&mut rt);
    let before = rt.focused_label();
    rt.app_mut().items.insert(0, "New");
    rt.rebuild();
    frame(&mut rt);
    let after = rt.focused_label();
    println!("E7a focused before insert={before:?} after insert at front={after:?}");
    assert_eq!(before, after, "keyed item lost focus on front insertion");
}

#[test]
fn e7b_unkeyed_insertion_follows_the_slot_as_documented() {
    let mut rt = Runtime::new(
        List {
            items: vec!["A", "B"],
            keyed: false,
        },
        Size::new(300.0, 300.0),
    );
    frame(&mut rt);
    tab(&mut rt);
    tab(&mut rt);
    let before = rt.focused_label();
    rt.app_mut().items.insert(0, "New");
    rt.rebuild();
    frame(&mut rt);
    let after = rt.focused_label();
    println!("E7b focused before insert={before:?} after insert at front={after:?}");
    assert_eq!(before, Some("B".to_owned()));
    assert_eq!(
        after,
        Some("A".to_owned()),
        "documented positional semantics changed"
    );
}

// ---------- E8: depth truncation ----------
struct Deep;
impl App for Deep {
    fn view(&mut self, _cx: &mut Cx<'_>) -> El {
        let mut el = text("leaf");
        for _ in 0..600 {
            el = col().child(el);
        }
        el
    }
    fn on_event(&mut self, _e: AppEvent, _cx: &mut Cx<'_>) -> Update {
        Update::None
    }
}

#[test]
fn e8_depth_overflow_is_reported() {
    let mut rt = Runtime::new(Deep, Size::new(200.0, 200.0));
    frame(&mut rt);
    let leaf = by_label(rt.arena(), "leaf").is_some();
    println!(
        "E8 nodes={} (expected 601) leaf_present={leaf} last_error={:?}",
        rt.arena().len(),
        rt.last_error()
    );
    assert!(
        leaf || rt.last_error().is_some(),
        "content silently dropped past MAX_EL_DEPTH"
    );
}
