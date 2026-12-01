//! 插件页面的分组授权、制品绑定与 Key 访问查询

use gateway_admin::{
    model::{
        MutationContext,
        audit::MutationAuditOperation,
        plugins::management::{KeyPluginPageAccess, PluginManagementTarget, PluginPageAccess},
    },
    ports::store::{AdminStoreError, AdminStoreErrorKind, AdminStoreResult},
};
use gateway_core::policy::ClientApiKeyId;
use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::super::{append_admin_audit_event_in_transaction, bump_config_revision_in_transaction};
use crate::{admin_store_error, mutation_audit};

const ENTITY: &str = "plugin page access";

fn not_found() -> AdminStoreError {
    AdminStoreError::new(
        AdminStoreErrorKind::NotFound,
        ENTITY,
        "plugin instance does not exist",
    )
}

fn unavailable() -> AdminStoreError {
    AdminStoreError::new(
        AdminStoreErrorKind::Unavailable,
        ENTITY,
        "plugin page access store is unavailable",
    )
}

pub(super) async fn load(pool: &PgPool, id: &str) -> AdminStoreResult<PluginPageAccess> {
    let id = Uuid::parse_str(id).map_err(|_| not_found())?;
    let (artifact_sha256, group_ids, read_paths) = sqlx::query_as(
        "select i.artifact_sha256,
                array(select g.account_group_id from plugin_page_access_groups g
                      where g.instance_id=p.instance_id order by g.account_group_id),
                coalesce(p.read_paths, '{}'::text[])
         from plugin_instances i
         left join plugin_page_access p on (p.instance_id,p.artifact_sha256)=(i.id,i.artifact_sha256)
         where i.id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|_| unavailable())?
    .ok_or_else(not_found)?;
    Ok(PluginPageAccess {
        group_ids,
        read_paths,
        artifact_sha256,
    })
}

pub(super) async fn replace(
    pool: &PgPool,
    id: &str,
    access: &PluginPageAccess,
    expected_revision: Option<u64>,
    context: &MutationContext,
) -> AdminStoreResult<()> {
    let instance_id = Uuid::parse_str(id).map_err(|_| not_found())?;
    if expected_revision.is_none() && !access.read_paths.is_empty() {
        return Err(AdminStoreError::new(
            AdminStoreErrorKind::Invalid,
            ENTITY,
            "plugin page read paths require a published instance revision",
        ));
    }
    let mut tx = pool.begin().await.map_err(|_| unavailable())?;
    // 先加全局 revision 锁，与实例和分组的管理写入保持相同锁顺序
    let config_revision = bump_config_revision_in_transaction(&mut tx)
        .await
        .map_err(|error| admin_store_error(ENTITY, error))?;
    let (digest, revision, enabled_and_accepted): (String, i64, bool) = sqlx::query_as(
        "select i.artifact_sha256, i.revision, i.enabled and a.accepted_at is not null
         from plugin_instances i join plugin_artifacts a on a.sha256=i.artifact_sha256
         where i.id=$1 for update of i",
    )
    .bind(instance_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| unavailable())?
    .ok_or_else(not_found)?;
    // 发布路由由 Admin 校验，事务内复核校验所用的实例目标仍然有效
    if digest != access.artifact_sha256
        || expected_revision.is_some_and(|expected| u64::try_from(revision) != Ok(expected))
        || (!access.read_paths.is_empty() && !enabled_and_accepted)
    {
        return Err(AdminStoreError::new(
            AdminStoreErrorKind::Conflict,
            ENTITY,
            "plugin page access target has changed",
        ));
    }

    let mut group_ids = access.group_ids.clone();
    group_ids.sort_unstable();
    group_ids.dedup();
    let enabled_groups: i64 =
        sqlx::query_scalar("select count(*) from account_groups where enabled and id=any($1)")
            .bind(&group_ids)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| unavailable())?;
    if usize::try_from(enabled_groups) != Ok(group_ids.len()) {
        return Err(AdminStoreError::new(
            AdminStoreErrorKind::Invalid,
            ENTITY,
            "plugin page access groups must exist and be enabled",
        ));
    }
    sqlx::query("delete from plugin_page_access where instance_id=$1")
        .bind(instance_id)
        .execute(&mut *tx)
        .await
        .map_err(|_| unavailable())?;
    if !group_ids.is_empty() || !access.read_paths.is_empty() {
        sqlx::query("insert into plugin_page_access(instance_id,artifact_sha256,read_paths) values ($1,$2,$3)")
            .bind(instance_id)
            .bind(&digest)
            .bind(&access.read_paths)
            .execute(&mut *tx)
            .await
            .map_err(|_| unavailable())?;
        sqlx::query(
            "insert into plugin_page_access_groups(instance_id,account_group_id)
             select $1, unnest($2::text[])",
        )
        .bind(instance_id)
        .bind(&group_ids)
        .execute(&mut *tx)
        .await
        .map_err(|_| unavailable())?;
    }
    append_admin_audit_event_in_transaction(
        &mut tx,
        mutation_audit(
            context,
            MutationAuditOperation::PluginPageAccessConfigure,
            &instance_id.to_string(),
            vec!["group_ids".into(), "read_paths".into()],
        ),
        config_revision,
    )
    .await
    .map_err(|error| admin_store_error(ENTITY, error))?;
    tx.commit().await.map_err(|_| unavailable())?;
    Ok(())
}

pub(super) async fn for_key(
    pool: &PgPool,
    key_id: &ClientApiKeyId,
    target: Option<&PluginManagementTarget>,
    read_path: Option<&str>,
) -> AdminStoreResult<Vec<KeyPluginPageAccess>> {
    if target.is_none() && read_path.is_some() {
        return Ok(Vec::new());
    }
    let mut query = QueryBuilder::<Postgres>::new(
        "select i.id, i.artifact_sha256, i.revision, p.read_paths
         from plugin_page_access p
         join plugin_instances i on (i.id,i.artifact_sha256)=(p.instance_id,p.artifact_sha256)
         join plugin_artifacts a on a.sha256=i.artifact_sha256
         where i.enabled and a.accepted_at is not null
           and exists (
               select 1 from client_api_keys k
               join client_api_key_groups kg on kg.client_api_key_id=k.id
               join account_groups g on g.id=kg.account_group_id
               join plugin_page_access_groups pg on pg.account_group_id=g.id
               where k.enabled and g.enabled and pg.instance_id=i.id and k.id=",
    );
    query.push_bind(key_id.as_str()).push(")");
    if let Some(target) = target {
        let (Ok(id), Ok(revision)) = (
            Uuid::parse_str(&target.instance_id),
            i64::try_from(target.revision),
        ) else {
            return Ok(Vec::new());
        };
        query
            .push(" and i.id=")
            .push_bind(id)
            .push(" and i.artifact_sha256=")
            .push_bind(&target.artifact_sha256)
            .push(" and i.revision=")
            .push_bind(revision);
    }
    if let Some(path) = read_path {
        query
            .push(" and ")
            .push_bind(path)
            .push("=any(p.read_paths)");
    }
    let rows = query
        .push(" order by i.id")
        .build_query_as::<(Uuid, String, i64, Vec<String>)>()
        .fetch_all(pool)
        .await
        .map_err(|_| unavailable())?;
    rows.into_iter()
        .map(|(id, artifact_sha256, revision, read_paths)| {
            Ok(KeyPluginPageAccess {
                target: PluginManagementTarget {
                    instance_id: id.to_string(),
                    artifact_sha256,
                    revision: u64::try_from(revision).map_err(|_| unavailable())?,
                },
                read_paths,
            })
        })
        .collect()
}
