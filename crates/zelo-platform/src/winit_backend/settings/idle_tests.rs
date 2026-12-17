use super::*;

#[test]
fn idle_probe_backs_off_even_on_stat_failure_and_input_restores_latency() -> Result<(), &'static str>
{
    let mut probe = SettingsProbe {
        current: DisplaySettings::default(),
        inner: Some(Inner {
            path: std::path::PathBuf::new(),
            seen_mtime: None,
            last_check: Instant::now(),
            interval: POLL,
        }),
    };
    for seconds in [1, 2, 4, 4] {
        let inner = probe.inner.as_mut().ok_or("missing probe")?;
        inner.last_check = Instant::now() - inner.interval;
        assert_eq!(probe.tick(), None);
        let last = probe.inner.as_ref().ok_or("missing probe")?.last_check;
        assert_eq!(probe.deadline(), Some(last + Duration::from_secs(seconds)));
        assert_eq!(probe.tick(), None);
    }
    let last = probe.inner.as_ref().ok_or("missing probe")?.last_check;
    probe.input();
    assert_eq!(probe.deadline(), Some(last + POLL));
    Ok(())
}
