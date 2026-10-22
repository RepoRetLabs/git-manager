use super::split_yaml_front_matter;

#[test]
fn split_yaml_front_matter_accepts_a_closed_block() {
    assert!(split_yaml_front_matter("---\ntitle: x\n---\n\n# H").is_some());
    assert!(split_yaml_front_matter("----\n---\n").is_none());
    assert!(split_yaml_front_matter("--- \nkey: v\n---\n").is_none());
}
