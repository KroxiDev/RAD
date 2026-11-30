use rad_runtime::exit;

fn unit_directives() -> Vec<(&'static str, &'static str)> {
    let unit = include_str!("../../../packaging/rad-runtime.service");
    let mut section = "";
    let mut directives = Vec::new();
    for line in unit.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
        } else if !line.starts_with('#') && !line.is_empty() {
            directives.push((section, line));
        }
    }
    directives
}

#[test]
fn the_unit_starts_when_the_runtime_reports_ready_within_a_bounded_wait() {
    let directives = unit_directives();
    for directive in [
        "Type=notify",
        "NotifyAccess=main",
        "TimeoutStartFailureMode=kill",
        "TimeoutStartSec=8s",
    ] {
        assert!(
            directives.contains(&("[Service]", directive)),
            "{directive}"
        );
    }
    assert!(!directives.contains(&("[Service]", "Type=simple")));
}

#[test]
fn the_unit_restarts_only_unexpected_failures_with_a_cap_and_never_the_blocking_code() {
    let directives = unit_directives();
    let has = |section: &str, directive: &str| directives.contains(&(section, directive));
    for directive in ["StartLimitBurst=5", "StartLimitIntervalSec=300"] {
        assert!(has("[Unit]", directive), "{directive}");
    }
    for directive in ["Restart=on-failure", "KillMode=mixed", "RestartSec=1"] {
        assert!(has("[Service]", directive), "{directive}");
    }
    assert!(
        has(
            "[Service]",
            &format!("RestartPreventExitStatus={}", exit::BLOCKING)
        ),
        "the blocking code in the unit must be the one the runtime exits with"
    );
    for growing in ["RestartSteps=", "RestartMaxDelaySec="] {
        assert!(
            directives
                .iter()
                .any(|(section, line)| *section == "[Service]" && line.starts_with(growing)),
            "{growing}"
        );
    }
}
