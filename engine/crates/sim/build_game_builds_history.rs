// Admission history at bad4e1cb; independent of the mutable production table.
const SHIPPED: &str = r#"{
 "format_version":1,
 "builds":[
  {"version":"0.111.0","dll_sha256":"0861bfa1df347538d932f22d580e75420f08082792eb914e53b4882764acdbe9","vanilla_fingerprint":"be4f87d1704bd6880d1b9d5f8f2989f6ed6b024a0e6a22f168b1e50f4e0820b8","ai_play_fingerprint":"be4f87d1704bd6880d1b9d5f8f2989f6ed6b024a0e6a22f168b1e50f4e0820b8",
   "characters":["IRONCLAD","SILENT","DEFECT","NECROBINDER","REGENT"],"simulator_target":false,"ai_play_publish":false,"evidence_only":true,"human_replay":[]},
  {"version":"0.113.0","dll_sha256":"a6cc282c52b96ad2e01d5692b1144b33aa8e3ba4e969582f648ecb13b2f751d7","vanilla_fingerprint":"123c23b4ef2cbbcaed43f1644a59e722e1077d7b5a66ed41c1f5fc6d6c5c3f3c","ai_play_fingerprint":"be4f87d1704bd6880d1b9d5f8f2989f6ed6b024a0e6a22f168b1e50f4e0820b8",
   "characters":["IRONCLAD","SILENT","DEFECT","NECROBINDER","REGENT","FOOL"],"simulator_target":false,"ai_play_publish":false,"evidence_only":false,
   "human_replay":[["sts2-human-run-v1","sts2-native-input-v1"],["sts2-human-run-v1","sts2-native-input-v2"],["sts2-human-run-v2","sts2-native-input-v1"],["sts2-human-run-v2","sts2-native-input-v2"]]},
  {"version":"0.113.1","dll_sha256":"62ecbe91093e1fa862de4329aac865209dcb297804caf0f0520d92d8c0b4a9c3","vanilla_fingerprint":"d4789bbccc7d21ddc8206d97be014965ce43f4e0446298539a2762009814545f","ai_play_fingerprint":"be4f87d1704bd6880d1b9d5f8f2989f6ed6b024a0e6a22f168b1e50f4e0820b8",
   "characters":["IRONCLAD","SILENT","DEFECT","NECROBINDER","REGENT","FOOL"],"simulator_target":true,"ai_play_publish":true,"evidence_only":false,
   "human_replay":[["sts2-human-run-v1","sts2-native-input-v1"],["sts2-human-run-v1","sts2-native-input-v2"],["sts2-human-run-v2","sts2-native-input-v1"],["sts2-human-run-v2","sts2-native-input-v2"]]}
 ]}"#;

#[test]
fn shipped_history_is_immutable_field_by_field() {
    let actual = super::parse(include_str!("../../game_builds.json")).unwrap();
    let pinned = super::parse(SHIPPED).unwrap();
    assert_eq!(actual.format_version, pinned.format_version);
    assert!(actual.builds.len() >= pinned.builds.len(), "history removed");
    for (index, expected) in pinned.builds.iter().enumerate() {
        assert_eq!(&actual.builds[index], expected, "shipped row {index} changed");
    }
}
