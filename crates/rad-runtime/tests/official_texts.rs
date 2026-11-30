//! Official two-state plugins fit the manifest wire budget and translate every state label.

#[test]
fn binary_official_manifests_fit_wire_budget_and_translate_all_state_labels() {
    const OFFICIAL_ICON_BYTES: usize = 4 * 1024;
    for bytes in [
        include_bytes!("../../../plugins/audio/manifest.json").as_slice(),
        include_bytes!("../../../plugins/obs/manifest.json").as_slice(),
    ] {
        assert!(bytes.len() <= 65536);
        let manifest = rad_plugin_contract::Document::new(bytes)
            .unwrap()
            .manifest(rad_plugin_contract::HOST_API, rad_plugin_host::TARGET)
            .unwrap();
        for action in &manifest.actions {
            assert!(action.visual.is_some());
        }
        for visual in &manifest.visuals {
            assert_eq!(visual.states.len(), 2);
            for state in &visual.states {
                assert!(
                    state
                        .icon
                        .as_ref()
                        .is_some_and(|i| i.len() <= 2 * OFFICIAL_ICON_BYTES)
                );
                assert!(manifest.translations["es"].contains_key(&state.label));
            }
        }
    }
}
