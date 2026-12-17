# Mutation candidates (2026-12-18) — recorded, NOT executed

No mutation tool was run. Each line is a candidate mutant and the named
test expected to kill it.

| Area | Mutant | Expected killer |
|---|---|---|
| Present scope | `present_scope = Full` → `Partial` on background change | `render_frame_damage::background_only_change_repaints_transparent_root`, `present_scope::web_background_only_change_uploads_full_surface` |
| Present scope | `last_present = if render_failed { None } else { present_scope }` → always `present_scope` | `present_scope::web_full_recovery_repaint_uploads_every_pixel` |
| Upload plan | drop the `scope == None && !valid` guard | `state::tests_damage::failed_render_after_resize_never_uploads_invalid_surface` |
| Upload retry | `pending = failures < MAX` → `true` | `state::tests_damage::persistent_canvas_failure_does_not_spin` |
| Layout retry | `layout_retry_pending()` → `false` | `zelo-harness` `present_scope::harness_does_not_settle_during_pending_layout_retry` |
| Layout retry | skip `has_dirty_nodes` stall gate | `layout_retry_tests::runtime_layout_failure_requests_another_frame` |
| Failed layout | allow anchors after failure | `layout_retry_tests` (anchor path) |
| Pointer cancel | cancel → `pointer_up` | `pointer_cancel::cancel_over_pressed_button_does_not_activate` |
| Pointer cancel | catalog `PointerCancel` arm removed | `catalog_cancel_drag::cancelled_slider_drag_stops_value_changes` |
| Invalidation | drop `tabular_nums` from `layout_differs` | `invalidation_contract::tabular_nums_change_remeasures_and_repaints` |
| Invalidation | drop `shadow_secondary` from `paint_differs` | `invalidation_contract::secondary_shadow_change_dirties_paint_only` |
| Invalidation | drop `border_sides` from `paint_differs` | `invalidation_contract::border_sides_change_dirties_paint_only` |
| Shadows | previous damage uses current shadow | `shadow_damage_incremental::dropping_both_layers_on_a_retained_card_erases_the_old_pixels` |
| Timers | `tick()` doesn't switch to Virtual | `timer_clock_tests::virtual_timer_clock_ignores_real_elapsed_time` |
| Timers | `next_deadline` falls back to `wall_anchor` | `timer_clock_tests::duration_max_never_causes_immediate_wake` |
| Timers | overflow/`settled` order reversed | existing `timers/tests.rs` ordering tests |
| Root identity | skip teardown on changed root key | `root_identity::changed_root_key_replaces_root_node` |
| A11y | drop inherited disabled | `a11y_ancestor::disabled_ancestor_suppresses_descendant_actions` |
| Selection | drop `selection_backward` publish swap | `selection_direction::backward_selection_preserves_accesskit_focus` |
| Selection | IME uses range start for forward | `selection_direction::ime_uses_active_selection_endpoint` |
| Overlay | parent origin ignores offsets | `overlay_anchors::anchored_overlay_in_translated_parent` |
| Slider | absolute zero step anchor restored | `zelo-kit` `slider_tests::slider_nonzero_min_pointer_matches_keyboard` |
| Text cache | `LayoutLookup::matches` skips one input field | `text::cache::extra_tests::layout_cache_distinguishes_all_shaping_inputs` |
| Text cache | `\[cfg(test)\]` get returns bucket first entry | `text::cache::extra_tests::layout_cache_handles_hash_collisions_correctly` |
| Text cache | oversized bypass removed | `text::cache::extra_tests::oversized_layout_bypasses_cache_without_evicting_working_set` |
| Dirty count | `mark_dirty` no increment | dirty-tracking tests (`arena` unit tests) |
| Dirty count | `clear_all_dirty` doesn't zero count | `arena::drain_dirty_tests` |
| Anchor index | never refresh on epoch change | `overlay_anchors::moving_anchor_updates_without_drift` |
| Verify capture | drop `merge_captured` | `verify_capture::verify_captures_error_on_first_resize_frame` |
| Verify names | revert stem to `{:.1}x` | `verify_capture::close_dpr_values_do_not_overwrite` |
| Boundaries | membership check removed | `check_boundaries_tests::unmapped_workspace_member_fails` |
| Boundaries | optional edge check removed | `check_boundaries_tests::optional_forbidden_edge_fails` |
| Packaging | `xml_escape` identity | `test_package_app_plist.py::test_names_requiring_escaping_round_trip` |
| Web host gate | drop FAIL line check | `test_run_web_host_check.sh` `fail-line` case |
| Web host gate | recreate `\|\| true` masking | `test_run_web_host_check.sh` `crash`/`empty` cases |
| GPU handoff | never replay retained target | `tests_present_handoff::{direct_present_clean_redraw_preserves_last_texture, direct_present_100_clean_redraws_do_not_exit}` (needs adapter) |
| GPU handoff | install doesn't clear slot | `tests_present_handoff::direct_present_device_rebuild_discards_old_generation` (needs adapter) |
| GPU parity | missing source returns `Ok` | `tests_direct_source::missing_direct_source_fails_parity_verification` (needs adapter) |
| Font registration | retain stale layout after loading a fallback | `late_fallback_registration_rebuilds_layout_and_repaints` |
| Wide layout | skip the final child in write-back | `wide_layout_writes_back_every_child` |
| Shutdown | allow enqueue or waker install after close | `wakeup::shutdown_tests` |
| Blink delivery | consume blink without toggling | `caret_toggles_rearms_and_stays_internal_on_both_clocks` |
| Catalog drag | omit cancel from end_drag | `catalog_drag_cancel_controls` |
| Polling | cap backoff at two seconds | `idle_probe_backs_off_even_on_stat_failure_and_input_restores_latency` |
| Native presentation | report success for stalled layout | `native_render_skips_stalled_layout` |
| Frame transaction | reset failures after main layout before anchor placement | `anchor_relayout_failure_fails_transaction_and_recovers` |
| Frame demand | ignore new layout epoch after a stall | `stalled_layout_retries_after_layout_epoch_changes` |
| Dirty queue | discard pending commit IDs when draining work | `work_queue_drain_preserves_deduplicated_commit_ids` |
| Dirty accounting | trust incremental count after mutable node access | `public_mutation_reconciles_dirty_count_and_paint_baseline` |
| Web host | read PASS markers in script text | `test_run_web_host_check.sh` script-only fixture |
| Reconciliation | use unrestricted mutable access for unchanged nodes | `unchanged_reconciliation_keeps_dirty_accounting_exact` |
| Wide siblings | trust the first key without checking the tail | `stable_wide_siblings_still_reconcile_descendants_and_detect_late_reorders` |
| Surface validity | treat old pixels as ready after failed anchor layout | `anchor_relayout_failure_fails_transaction_and_recovers` |
