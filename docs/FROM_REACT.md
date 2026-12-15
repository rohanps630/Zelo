# From React to Zelo

A mapping for React developers arriving at Zelo. Zelo is a native Rust UI
framework with a deliberately similar *shape* — declarative `view()`,
state-backed components, keyed lists — but an explicit runtime underneath:
app-owned state, retained keyed nodes, and re-renders you trigger yourself
(the rationale is `prompts/ZELO_VISION.md` §5; the decision record is
`docs/adr/0006-explicit-ergonomics.md`).

## The mapping

| React | Zelo | Notes |
|---|---|---|
| Function component | Plain struct with `view(&self, theme) -> El` + `update(&mut self, msg)` | No hooks, no trait to implement (decision D7). The parent owns children as fields and forwards their messages. |
| `useState` | A field on the app (or child) struct | State is a plain Rust field; there is no setter different from assignment. |
| `onClick={() => ...}` | `.on_press(Msg::..)` → `App::on_message` | Typed payloads, not closures: `on_press(RowMsg::Delete(id))`. Pointer, Enter/Space and AccessKit clicks all deliver it exactly once, and the runtime rebuilds afterwards (D2) — forgetting `Update::Rebuild` is no longer possible for element messages. |
| Controlled `<input value onChange>` | `TextEdit` field + `cx.edit_field(&mut self.draft, &event).into()` | The instance id stamped by `view_auto` routes typing/IME/keys/clipboard to the focused field. No `.key()` path to keep in sync. |
| CSS `:hover` / `:focus` | `*_auto` widgets, or `hover_bg`/`active_bg`/`focus_*` builders | State-free widgets paint hover/press/focus declaratively from runtime interaction state; the baked kit-internal forms (ADR 0011, `zelo_kit` only) take an `InteractionState` you resolve with `cx.state_of(..)`. |
| CSS variables / `ThemeContext` | `App::theme()` override + `cx.theme()` | One ambient theme copied into every handler context; widgets still take `&Theme` explicitly because the kit cannot see `Cx`. |
| `key={id}` on list items | `.key(id)` on every dynamic row | Identity is by key, scoped under the parent. Unkeyed dynamic children shift identity by slot (debug builds warn, `ZELO-016`). |
| `{cond && <X/>}` | `.when(cond, \|el\| ..)` / `.when_some(opt, \|el, v\| ..)` | Conditional builders on `El`; the `Option` value is handed to the closure. |
| `useEffect` timers / fetches | `cx.after`/`cx.after_tagged` + `TaskSlot` | Owned background work: `slot.begin()` → token; stale deliveries are dropped. See `docs/APP_LIFECYCLE.md` and the async recipe. |
| React DevTools / inspector | `zelo inspect <topic>` + `zelo::harness::inspect` | Read-only JSON dumps (tree/layout/paint/focus/a11y/theme/frame/cache/diagnostics) of the settled tree, with construction sites in debug builds. |

Not in the table because there is no equivalent — and that is deliberate:
hooks, a virtual DOM diff you don't control, CSS, a DOM, hot reload, and
multi-window. `docs/adr/0006-explicit-ergonomics.md` records why the
ergonomics here are explicit (`on_press` + guaranteed rebuild,
instance-id field binding, ambient theme) rather than reactive.

## The same small app, both ways

React (illustrative TypeScript; not compiled here):

```tsx
function App() {
  const [count, setCount] = useState(0);
  const [draft, setDraft] = useState("");
  return (
    <div>
      <p>Count: {count}</p>
      <button onClick={() => setCount(count + 1)}>Increment</button>
      <input
        value={draft}
        placeholder="Note"
        onChange={(e) => setDraft(e.target.value)}
      />
      {draft && <p>Hello, {draft}</p>}
    </div>
  );
}
```

Zelo. This is verbatim from `crates/zelo/examples/from_react.rs` (which
compiles as an example and is driven end-to-end by
`crates/zelo/tests/from_react_example.rs`), minus imports and `main()`:

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Increment,
}

pub struct ReactMirrorApp {
    pub count: u32,
    pub draft: TextEdit,
}

impl App for ReactMirrorApp {
    fn view(&mut self, cx: &mut Cx<'_>) -> El {
        let theme = *cx.theme();
        let greeting = (!self.draft.text().is_empty())
            .then(|| format!("Hello, {}", self.draft.text()));
        col()
            .key("root")
            .p(theme.space_xl)
            .gap(theme.space_md)
            .children([
                text(format!("Count: {}", self.count))
                    .fg(theme.text)
                    .font_size(theme.font_lg),
                button("Increment").on_press(Msg::Increment),
                self.draft.view_auto(&theme, true).w(300.0),
            ])
            .when_some(greeting, |el, message| {
                el.child(text(message).fg(theme.text_secondary))
            })
    }

    fn on_event(&mut self, event: AppEvent, cx: &mut Cx<'_>) -> Update {
        cx.edit_field(&mut self.draft, &event).into()
    }

    fn on_message(&mut self, message: WorkerMessage, _cx: &mut Cx<'_>) -> Update {
        if message.downcast_ref::<Msg>() == Some(&Msg::Increment) {
            self.count = self.count.saturating_add(1);
        }
        Update::None // Element messages rebuild automatically (D2).
    }
}
```

Reading it against the React version:

- `useState(0)` / `useState("")` became two fields. There is no setter
  function and no `Object.is` bailout: you mutate, then the runtime
  rebuilds when the handler says so (element messages always rebuild).
- `onClick` became `.on_press(Msg::Increment)`: data, not a closure. The
  same payload arrives for keyboard and assistive-technology activation,
  and the element is focusable and announced as a button automatically.
- The controlled input is a `TextEdit` value owned by the app;
  `edit_field` routes the event to it only while its painted node holds
  focus — routing by instance, never by label or key path.
- `{cond && <p>}` became `.when_some(greeting, ..)` where `greeting` is
  computed from state in `view()`.

## What's different, and why

Vision §5 is explicit: "app-owned state, explicit runtime behaviour,
retained keyed nodes, reconciliation, and declarative composition" are
the model to preserve, with "no hidden global state and implicit
synchronisation", and no React-style hooks or hidden reactive store
without demonstrated need (see the §20 decision register). The visible
consequences:

- **Re-renders are explicit.** Mutating state in `on_event`/`on_action`
  returns `Update::Rebuild`; forgetting it keeps the old frame (and the
  `#[must_use]` on `Update` makes dropping one a warning). Element
  messages are the one exception: they always rebuild exactly once (D2),
  because a control payload is almost always a state change. Background
  and timer messages keep explicit semantics.
- **`view()` is pure and runs on rebuilds only.** It re-plans the whole
  tree from state (cheap retained-node reconciliation keeps `NodeId`s),
  and debug builds report arena mutation during `view()`. There is no
  bailout-by-identity and no memoization hook to reach for in v0.10.
- **Composition is structs, not a component model.** A child owns its
  state as a field; its messages carry an instance id so two instances
  never cross-talk (see `examples/components.rs`). There is no lifecycle
  beyond `init`, no context API beyond the ambient theme.
- **Identity is keys, not positions (for dynamic data).** Reordering a
  keyed list moves nodes; reordering an unkeyed one shifts slots (the
  debug `ZELO-016` warning exists because this footgun is silent
  otherwise). Focus, springs and interaction state follow the key.
- **Effects are explicit ownership.** Timers and background work are
  `TaskSlot`-owned; unmounting or cancelling stales the token and the
  runtime drops late deliveries. There is no cleanup-return convention.
- **No DOM, no CSS.** Layout is a flex/grid engine (`taffy`) over logical
  pixels, styled through builder calls and `Theme` tokens. The web
  target is an experimental mirror, not a DOM renderer.
- **One window, one backend choice.** The CPU/GPU backend is chosen once
  at startup (`zelo::run` / `zelo::run_gpu`); there is no automatic
  switching and no multi-window (deferred in the register).

If you miss a React feature, check `docs/adr/` and the §20 register
before proposing it: reconsideration needs new evidence stated against
the original decision.

## Where to go next

- `docs/llms.txt` — the 24-line agent index (start here for any task).
- `docs/API_BRIEF.md` — the generated API surface.
- `docs/RECIPES.md` — tested patterns (forms, CRUD, async, dialogs,
  navigation, reorder, palette, settings).
- `docs/AGENT_APP_GUIDE.md` — building an app end to end.
- `cargo run -p zelo --example from_react` — this page, running.
