#[test]
#[ignore = "requires an original DLL FullRunOracle capture"]
fn original_special_card_capture_converts() {
    let payload = std::fs::read(std::env::var_os("HPR_SPECIAL_CAPTURE").unwrap()).unwrap();
    let recording = sts2_human_replay::load_evidence(&payload).unwrap();
    let verified = sts2_human_replay::verify(&recording).unwrap();
    assert!(verified.steps().iter().any(|step| matches!(step.command,
        sts2_native_obs::Command::Solo(
            sts2_native_obs::SoloCommand::PickSpecialCard { .. }))));
}
