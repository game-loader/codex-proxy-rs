//! 验证 Key 页面授权查询、替换事务及分组与制品的授权生命周期

use gateway_admin::{
    model::{
        Revision,
        audit::MutationAuditOperation,
        plugins::{
            PluginSource,
            instances::PluginInstanceMutation,
            management::{PluginManagementTarget, PluginPageAccess},
        },
    },
    ports::{plugins::PluginStore, store::AdminStoreErrorKind},
};
use gateway_core::policy::ClientApiKeyId;
use gateway_store::postgres::PgPluginStore;

use super::{
    super::TestDatabase,
    artifacts::{artifact, context, initialize_revision},
    instances::instance,
};

const GROUP_A: &str = "grp_11111111111111111111111111111111";
const GROUP_B: &str = "grp_22222222222222222222222222222222";

async fn add_groups(database: &TestDatabase) {
    sqlx::query(
        "insert into account_groups (id,name,color,created_at,updated_at)
         select id,id,'#112233FF',now(),now() from unnest($1::text[]) as group_ids(id)",
    )
    .bind([GROUP_A, GROUP_B].as_slice())
    .execute(&database.pool)
    .await
    .unwrap();
}

async fn add_key(database: &TestDatabase, id: &str, groups: &[&str]) -> ClientApiKeyId {
    sqlx::query(
        "insert into client_api_keys (id,name,key,created_at,updated_at) values ($1,$1,$1,now(),now())",
    )
    .bind(id)
    .execute(&database.pool)
    .await
    .unwrap();
    sqlx::query(
        "insert into client_api_key_groups (client_api_key_id,account_group_id,created_at)
         select $1,id,now() from unnest($2::text[]) as group_ids(id)",
    )
    .bind(id)
    .bind(groups)
    .execute(&database.pool)
    .await
    .unwrap();
    ClientApiKeyId::new(id).unwrap()
}

async fn accepted_artifact(
    store: &PgPluginStore,
    digest: char,
    version: &str,
) -> (String, Revision) {
    let mut inspected = artifact(digest, &["linux-x86_64"]);
    inspected.metadata.version = version.into();
    let digest = store
        .install_artifact(inspected, PluginSource::Upload, &context())
        .await
        .unwrap()
        .artifact
        .metadata
        .sha256;
    let accepted = store.accept_artifact(&digest, &context()).await.unwrap();
    (digest, accepted.config_revision)
}

async fn enabled_instance(store: &PgPluginStore) -> PluginInstanceMutation {
    let (digest, revision) = accepted_artifact(store, 'a', "1.0.0").await;
    let mut input = instance(digest);
    input.enabled = true;
    store
        .save_instance(input, revision, &context())
        .await
        .unwrap()
}

fn target(saved: &PluginInstanceMutation) -> PluginManagementTarget {
    PluginManagementTarget {
        instance_id: saved.instance.id.clone(),
        artifact_sha256: saved.instance.artifact_sha256.clone(),
        revision: saved.instance.revision.get(),
    }
}

fn access(target: &PluginManagementTarget, groups: &[&str], paths: &[&str]) -> PluginPageAccess {
    PluginPageAccess {
        artifact_sha256: target.artifact_sha256.clone(),
        group_ids: groups.iter().map(ToString::to_string).collect(),
        read_paths: paths.iter().map(ToString::to_string).collect(),
    }
}

#[tokio::test]
async fn key_plugin_page_access_requires_enabled_explicit_membership_and_exact_target() {
    let Some(database) = TestDatabase::create("key_plugin_page_access").await else {
        return;
    };
    initialize_revision(&database).await;
    add_groups(&database).await;
    let key = add_key(&database, "page-member", &[GROUP_A, GROUP_B]).await;
    let all_accounts = add_key(&database, "page-all-accounts", &[]).await;
    let store = PgPluginStore::new(database.pool.clone());
    let target = target(&enabled_instance(&store).await);
    let id = &target.instance_id;
    let grant = access(&target, &[GROUP_A, GROUP_B], &["stats", "summary"]);
    store
        .replace_plugin_page_access(id, &grant, Some(target.revision), &context())
        .await
        .unwrap();
    // 授权只读生命周期和分组事实，不解码实例密钥
    let uuid = uuid::Uuid::parse_str(id).unwrap();
    sqlx::query(
        "update plugin_instance_secrets set secrets_json='{\"token\":false}' where instance_id=$1",
    )
    .bind(uuid)
    .execute(&database.pool)
    .await
    .unwrap();
    for (requested_target, path) in [
        (None, None),
        (Some(&target), None),
        (Some(&target), Some("stats")),
    ] {
        let rows = store
            .key_plugin_page_access(&key, requested_target, path)
            .await
            .unwrap();
        let [row] = rows.as_slice() else {
            panic!("两个匹配分组仍只返回一个目标");
        };
        assert_eq!(row.target, target);
        assert_eq!(row.read_paths, grant.read_paths);
    }
    for path in ["stat", "stats/weekly", "Stats", "stats?limit=1"] {
        assert!(
            store
                .key_plugin_page_access(&key, Some(&target), Some(path))
                .await
                .unwrap()
                .is_empty()
        );
    }
    for changed in [
        PluginManagementTarget {
            revision: target.revision + 1,
            ..target.clone()
        },
        PluginManagementTarget {
            artifact_sha256: "b".repeat(64),
            ..target.clone()
        },
        PluginManagementTarget {
            instance_id: uuid::Uuid::now_v7().to_string(),
            ..target.clone()
        },
    ] {
        assert!(
            store
                .key_plugin_page_access(&key, Some(&changed), None)
                .await
                .unwrap()
                .is_empty()
        );
    }
    assert!(
        store
            .key_plugin_page_access(&all_accounts, None, None)
            .await
            .unwrap()
            .is_empty()
    );

    // 每次读取按当前事实判断，包括登录后发生的停用、信任撤回或成员移除
    for (deny, restore, value) in [
        (
            "update client_api_keys set enabled=false where id=$1",
            "update client_api_keys set enabled=true where id=$1",
            key.as_str(),
        ),
        (
            "update account_groups set enabled=false where id=any($1::text[])",
            "update account_groups set enabled=true where id=any($1::text[])",
            &format!("{{{GROUP_A},{GROUP_B}}}"),
        ),
        (
            "update plugin_instances set enabled=false where id=cast($1 as uuid)",
            "update plugin_instances set enabled=true where id=cast($1 as uuid)",
            id.as_str(),
        ),
        (
            "update plugin_artifacts set accepted_at=null where sha256=$1",
            "update plugin_artifacts set accepted_at=now() where sha256=$1",
            target.artifact_sha256.as_str(),
        ),
    ] {
        sqlx::query(deny)
            .bind(value)
            .execute(&database.pool)
            .await
            .unwrap();
        assert!(
            store
                .key_plugin_page_access(&key, Some(&target), Some("stats"))
                .await
                .unwrap()
                .is_empty()
        );
        sqlx::query(restore)
            .bind(value)
            .execute(&database.pool)
            .await
            .unwrap();
    }
    assert_eq!(
        store
            .key_plugin_page_access(&key, None, None)
            .await
            .unwrap()
            .len(),
        1
    );
    let replacement = access(&target, &[GROUP_B], &["summary"]);
    store
        .replace_plugin_page_access(id, &replacement, Some(target.revision), &context())
        .await
        .unwrap();
    assert_eq!(store.plugin_page_access(id).await.unwrap(), replacement);
    assert!(
        store
            .key_plugin_page_access(&key, Some(&target), Some("stats"))
            .await
            .unwrap()
            .is_empty()
    );
    sqlx::query(
        "delete from client_api_key_groups where client_api_key_id=$1 and account_group_id=$2",
    )
    .bind(key.as_str())
    .bind(GROUP_B)
    .execute(&database.pool)
    .await
    .unwrap();
    assert!(
        store
            .key_plugin_page_access(&key, None, None)
            .await
            .unwrap()
            .is_empty()
    );
    database.close().await;
}

#[tokio::test]
async fn page_access_replacement_checks_revision_and_commits_one_global_revision_and_audit() {
    let Some(database) = TestDatabase::create("plugin_page_access_revision").await else {
        return;
    };
    initialize_revision(&database).await;
    add_groups(&database).await;
    let store = PgPluginStore::new(database.pool.clone());
    let saved = enabled_instance(&store).await;
    let target = target(&saved);
    let id = &target.instance_id;
    let grant = access(&target, &[GROUP_A], &["stats"]);
    assert_eq!(
        store.plugin_page_access(id).await.unwrap(),
        access(&target, &[], &[])
    );
    store
        .replace_plugin_page_access(id, &grant, Some(target.revision), &context())
        .await
        .unwrap();

    let snapshot = store.load_instances().await.unwrap();
    assert_eq!(
        snapshot.config_revision.get(),
        saved.config_revision.get() + 1
    );
    assert_eq!(snapshot.instances[0].revision, saved.instance.revision);
    let (action, entity_kind) = MutationAuditOperation::PluginPageAccessConfigure.classification();
    let audit: Vec<(String, String, String, Vec<String>)> = sqlx::query_as(
        "select action,entity_kind,entity_ref,changed_fields from admin_audit_events where config_revision=$1",
    )
    .bind(i64::try_from(snapshot.config_revision.get()).unwrap())
    .fetch_all(&database.pool)
    .await
    .unwrap();
    assert_eq!(
        audit,
        vec![(
            action.into(),
            entity_kind.into(),
            id.clone(),
            vec!["group_ids".into(), "read_paths".into()]
        )]
    );

    sqlx::query("update account_groups set enabled=false where id=$1")
        .bind(GROUP_B)
        .execute(&database.pool)
        .await
        .unwrap();
    let stale = PluginPageAccess {
        artifact_sha256: "b".repeat(64),
        ..access(&target, &[], &[])
    };
    for (input, expected, kind) in [
        (
            access(&target, &[GROUP_B], &["summary"]),
            Some(target.revision),
            AdminStoreErrorKind::Invalid,
        ),
        (
            access(&target, &["grp_33333333333333333333333333333333"], &[]),
            None,
            AdminStoreErrorKind::Invalid,
        ),
        (grant.clone(), None, AdminStoreErrorKind::Invalid),
        (
            access(&target, &[], &["summary"]),
            Some(target.revision + 1),
            AdminStoreErrorKind::Conflict,
        ),
        (stale, None, AdminStoreErrorKind::Conflict),
    ] {
        let error = store
            .replace_plugin_page_access(id, &input, expected, &context())
            .await
            .unwrap_err();
        assert_eq!(error.kind(), kind);
    }
    assert_eq!(store.plugin_page_access(id).await.unwrap(), grant);
    assert_eq!(
        store.load_instances().await.unwrap().config_revision,
        snapshot.config_revision
    );

    let disabled_revision = store
        .disable_instances(
            std::slice::from_ref(id),
            snapshot.config_revision,
            &context(),
        )
        .await
        .unwrap();
    assert_eq!(store.plugin_page_access(id).await.unwrap(), grant);
    let error = store
        .replace_plugin_page_access(id, &grant, Some(disabled_revision.get()), &context())
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AdminStoreErrorKind::Conflict);
    let cleared = access(&target, &[], &[]);
    store
        .replace_plugin_page_access(id, &cleared, None, &context())
        .await
        .unwrap();
    assert_eq!(store.plugin_page_access(id).await.unwrap(), cleared);
    database.close().await;
}

#[tokio::test]
async fn page_access_survives_same_artifact_edits_but_cascades_on_delete_and_resets_on_switch() {
    let Some(database) = TestDatabase::create("plugin_page_access_lifecycle").await else {
        return;
    };
    initialize_revision(&database).await;
    add_groups(&database).await;
    let key = add_key(&database, "page-member", &[GROUP_A]).await;
    let store = PgPluginStore::new(database.pool.clone());
    let saved = enabled_instance(&store).await;
    let original = target(&saved);
    let id = &original.instance_id;
    let grant = access(&original, &[GROUP_A, GROUP_B], &[]);
    store
        .replace_plugin_page_access(id, &grant, None, &context())
        .await
        .unwrap();

    let (new_digest, revision) = accepted_artifact(&store, 'b', "2.0.0").await;
    let mut edited = saved.instance.clone();
    edited.name = "Renamed".into();
    let edited = store
        .save_instance(edited, revision, &context())
        .await
        .unwrap();
    let current = target(&edited);
    assert!(
        store
            .key_plugin_page_access(&key, Some(&original), None)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store
            .key_plugin_page_access(&key, Some(&current), None)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        store
            .key_plugin_page_access(&key, Some(&current), Some("stats"))
            .await
            .unwrap()
            .is_empty()
    );

    sqlx::query("delete from account_groups where id=$1")
        .bind(GROUP_B)
        .execute(&database.pool)
        .await
        .unwrap();
    assert_eq!(
        store.plugin_page_access(id).await.unwrap(),
        access(&original, &[GROUP_A], &[])
    );

    let mut switched = edited.instance;
    switched.artifact_sha256 = new_digest;
    let switched = store
        .save_instance(switched, edited.config_revision, &context())
        .await
        .unwrap();
    assert_eq!(
        store.plugin_page_access(id).await.unwrap(),
        access(&target(&switched), &[], &[])
    );
    assert!(
        store
            .key_plugin_page_access(&key, None, None)
            .await
            .unwrap()
            .is_empty()
    );
    let restored = store
        .save_instance(saved.instance, switched.config_revision, &context())
        .await
        .unwrap();
    assert_eq!(
        store.plugin_page_access(id).await.unwrap(),
        access(&original, &[], &[])
    );
    assert!(
        store
            .key_plugin_page_access(&key, None, None)
            .await
            .unwrap()
            .is_empty()
    );

    store
        .replace_plugin_page_access(id, &access(&original, &[GROUP_A], &[]), None, &context())
        .await
        .unwrap();
    let configured = store.load_instances().await.unwrap().config_revision;
    let disabled = store
        .disable_instances(std::slice::from_ref(id), configured, &context())
        .await
        .unwrap();
    let deleted = store
        .delete_instance(id, disabled, &context())
        .await
        .unwrap();
    assert_eq!(
        store.plugin_page_access(id).await.unwrap_err().kind(),
        AdminStoreErrorKind::NotFound
    );
    store
        .save_instance(restored.instance, deleted, &context())
        .await
        .unwrap();
    assert_eq!(
        store.plugin_page_access(id).await.unwrap(),
        access(&original, &[], &[])
    );
    assert!(
        store
            .key_plugin_page_access(&key, None, None)
            .await
            .unwrap()
            .is_empty()
    );
    database.close().await;
}
