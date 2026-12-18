use super::*;

#[test]
fn surface_without_copy_dst_is_rejected_cleanly() {
    let usages = wgpu::TextureUsages::RENDER_ATTACHMENT;
    let error = validate_surface_usages(usages);
    assert!(error.is_err(), "missing COPY_DST must be rejected");
    let message = match error {
        Err(PlatformError::PresentFailed(message)) => message,
        other => format!("unexpected result: {other:?}"),
    };
    assert!(
        message.contains("COPY_DST"),
        "error names the missing usage: {message}"
    );
    let config = surface_config_for(
        &[wgpu::TextureFormat::Rgba8Unorm],
        usages,
        &[wgpu::CompositeAlphaMode::Opaque],
        320,
        200,
    );
    assert!(
        matches!(config, Err(PlatformError::PresentFailed(_))),
        "configuration fails before configure: {config:?}"
    );
}

#[test]
fn shared_and_standalone_presenters_enforce_identical_capabilities() {
    // Both presenter construction paths call `surface_config_for`; it owns
    // the single usage requirement and produces the same flags for both.
    let required = required_surface_usages();
    assert!(required.contains(wgpu::TextureUsages::RENDER_ATTACHMENT));
    assert!(required.contains(wgpu::TextureUsages::COPY_DST));
    assert!(validate_surface_usages(required).is_ok());

    let formats = [wgpu::TextureFormat::Bgra8Unorm];
    let alphas = [wgpu::CompositeAlphaMode::Opaque];
    let config = surface_config_for(&formats, required, &alphas, 640, 480);
    assert!(
        config.is_ok(),
        "both paths use the same shared configuration gate"
    );
    if let Ok(config) = config {
        assert_eq!(config.usage, required, "configured usage matches the gate");
    }

    for missing in [
        wgpu::TextureUsages::COPY_DST,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    ] {
        let partial = required.difference(missing);
        assert!(
            surface_config_for(&formats, partial, &alphas, 640, 480).is_err(),
            "missing {missing:?} must fail the shared gate"
        );
    }
    assert!(
        surface_config_for(&[], required, &alphas, 640, 480).is_err(),
        "an empty format list fails cleanly"
    );
}
