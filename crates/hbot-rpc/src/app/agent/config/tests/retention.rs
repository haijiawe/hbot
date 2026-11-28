use crate::app::test_support::TempDir;

use super::super::SessionRetentionConfig;

#[test]
fn session_retention_is_opt_in_and_rejects_zero() {
    let dir = TempDir::new("agent-config-retention");
    assert!(
        SessionRetentionConfig::resolve(dir.path())
            .expect("缺省不启用")
            .is_none(),
        "没写保留字段时不能自动清理"
    );

    std::fs::write(
        dir.path().join("agent.json"),
        r#"{"maxSessions": 5, "maxSessionAgeDays": 30}"#,
    )
    .expect("写 agent.json");
    let config = SessionRetentionConfig::resolve(dir.path())
        .expect("保留配置可解析")
        .expect("写了字段就启用");
    assert_eq!(config.max_count, Some(5));
    assert_eq!(config.max_age_days, Some(30));

    std::fs::write(
        dir.path().join("agent.json"),
        r#"{"maxSessions": 0, "maxSessionAgeDays": 30}"#,
    )
    .expect("写零值");
    assert!(
        SessionRetentionConfig::resolve(dir.path()).is_err(),
        "0 不能被悄悄当成不限制"
    );
}
