//! 中转模型目录解析测试

use provider_newapi::parse_models;

#[test]
fn model_list_is_sorted_deduplicated_and_filtered() {
    let body = br#"{"data":[{"id":"glm-5.3"},{"id":"deepseek-v4-flash"},{"id":"glm-5.3"},{"id":"bad id"},{"id":""},{"object":"model"}]}"#;
    assert_eq!(
        parse_models(body).unwrap(),
        ["deepseek-v4-flash", "glm-5.3"]
    );
    assert!(parse_models(b"{}").is_err());
    assert!(parse_models(b"not json").is_err());
}
