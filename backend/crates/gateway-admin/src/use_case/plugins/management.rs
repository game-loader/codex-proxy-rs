//! 插件管理请求的目标解析、身份授权与运行时分派

use std::sync::Arc;

use gateway_core::policy::ClientApiKeyId;
use gateway_core::routing::extensions::ExtensionSetReference;
use gateway_core::runtime::RuntimeSnapshotHandle;

use crate::{
    model::{
        AdminError, AdminErrorKind,
        auth::{AdminPrincipal, AdminRequestContext},
        plugins::{
            instances::PluginInstance,
            management::{
                KeyPluginPageAccess, PluginManagementRequest, PluginManagementResponse,
                PluginManagementTarget, PluginManagementView, PluginPageAccess, is_key_json,
            },
        },
    },
    ports::{plugin_management::PluginManagement, plugins::PluginStore},
};

use crate::use_case::map_store_error;

/// 菜单来自发布视图；每次业务动作复核持久实例，旧页面不能继续使用已停用或换版的目标
pub struct PluginManagementService {
    runtime: Arc<dyn PluginManagement>,
    store: Arc<dyn PluginStore>,
    published: RuntimeSnapshotHandle,
}

impl PluginManagementService {
    /// 页面发起模型请求前复核持久目标与当前发布代次；长响应可重复调用以收敛撤销
    pub async fn validate_target(&self, target: &PluginManagementTarget) -> Result<(), AdminError> {
        let reference = self.authorize(target).await?;
        self.runtime.validate_target(&reference, target).await
    }

    pub async fn start_callback(
        &self,
        target: &PluginManagementTarget,
        command: crate::model::plugins::management::StartPluginManagementCallback,
        context: &crate::model::auth::AdminRequestContext,
    ) -> Result<crate::model::plugins::management::PluginManagementCallbackTicket, AdminError> {
        let reference = self.authorize(target).await?;
        self.runtime
            .start_callback(&reference, target, command, context)
            .await
    }

    pub async fn callback(
        &self,
        target: &PluginManagementTarget,
        state: &str,
        request: PluginManagementRequest,
    ) -> Result<PluginManagementResponse, AdminError> {
        let reference = self.authorize(target).await?;
        self.runtime
            .callback(&reference, target, state, request)
            .await
    }

    #[must_use]
    pub fn new(
        runtime: Arc<dyn PluginManagement>,
        store: Arc<dyn PluginStore>,
        published: RuntimeSnapshotHandle,
    ) -> Self {
        Self {
            runtime,
            store,
            published,
        }
    }

    pub async fn views(&self) -> Result<Vec<PluginManagementView>, AdminError> {
        let Some(reference) = self.reference()? else {
            return Ok(Vec::new());
        };
        let mut views = self.runtime.views(&reference).await?;
        let snapshot = self
            .store
            .load_instances()
            .await
            .map_err(|_| AdminError::unavailable("无法复核插件页面授权"))?;
        views.retain(|view| {
            snapshot
                .instances
                .iter()
                .any(|instance| matches(instance, &view.target))
        });
        Ok(views)
    }

    pub async fn page_access(
        &self,
        id: &str,
        context: &AdminRequestContext,
    ) -> Result<PluginPageAccess, AdminError> {
        require_admin(context)?;
        self.store
            .plugin_page_access(id)
            .await
            .map_err(|error| map_store_error(error, "plugin page access"))
    }

    pub async fn replace_page_access(
        &self,
        id: &str,
        mut access: PluginPageAccess,
        context: &AdminRequestContext,
    ) -> Result<(), AdminError> {
        require_admin(context)?;
        access.group_ids.sort_unstable();
        access.group_ids.dedup();
        access.read_paths.sort_unstable();
        access.read_paths.dedup();
        let expected_revision = if access.read_paths.is_empty() {
            None
        } else {
            let Some(reference) = self.reference()? else {
                return Err(AdminError::conflict("插件页面尚未发布"));
            };
            let view = self
                .runtime
                .views(&reference)
                .await?
                .into_iter()
                .find(|view| {
                    view.target.instance_id == id
                        && view.target.artifact_sha256 == access.artifact_sha256
                })
                .ok_or_else(|| AdminError::conflict("插件页面尚未发布或制品已变化"))?;
            if !access.read_paths.iter().all(|path| {
                view.routes
                    .iter()
                    .any(|route| route.path == *path && route.allows_key_read())
            }) {
                return Err(AdminError::invalid(
                    "请选择已注册且支持 JSON 响应的 GET 路径",
                ));
            }
            Some(view.target.revision)
        };
        self.store
            .replace_plugin_page_access(id, &access, expected_revision, &context.mutation_context())
            .await
            .map_err(|error| map_store_error(error, "plugin page access"))
    }

    pub async fn key_views(
        &self,
        key: &ClientApiKeyId,
    ) -> Result<Vec<PluginManagementView>, AdminError> {
        let Some(reference) = self.reference()? else {
            return Ok(Vec::new());
        };
        let grants = self
            .store
            .key_plugin_page_access(key, None, None)
            .await
            .map_err(|error| map_store_error(error, "plugin page access"))?;
        if grants.is_empty() {
            return Ok(Vec::new());
        }
        let views = self.runtime.views(&reference).await?;
        Ok(views
            .into_iter()
            .filter_map(|mut view| {
                let grant = grants.iter().find(|grant| grant.target == view.target)?;
                view.configuration_schema = serde_json::json!({});
                view.callbacks.clear();
                view.routes.retain_mut(|route| {
                    if !route.allows_key_read() || !grant.read_paths.contains(&route.path) {
                        return false;
                    }
                    route.request_content_types.clear();
                    route
                        .response_content_types
                        .retain(|mime| is_key_json(mime));
                    true
                });
                Some(view)
            })
            .collect())
    }

    pub async fn key_resource(
        &self,
        key: &ClientApiKeyId,
        target: &PluginManagementTarget,
        path: &str,
    ) -> Result<PluginManagementResponse, AdminError> {
        let reference = self.authorize_key(key, target, None).await?;
        self.runtime.resource(&reference, target, path, false).await
    }

    pub async fn key_read(
        &self,
        key: &ClientApiKeyId,
        target: &PluginManagementTarget,
        path: String,
        query: String,
    ) -> Result<PluginManagementResponse, AdminError> {
        let reference = self.authorize_key(key, target, Some(&path)).await?;
        // 管理请求和 Runtime 的入口快照独立携带请求头，两处均不继承浏览器凭据
        let request = PluginManagementRequest {
            request_context: None,
            method: "GET".into(),
            path,
            query,
            content_type: None,
            headers: Vec::new(),
            body: Vec::new(),
            request_id: uuid::Uuid::now_v7().to_string(),
        };
        self.runtime
            .handle_key_read(&reference, target, request)
            .await
    }

    async fn authorize_key(
        &self,
        key: &ClientApiKeyId,
        target: &PluginManagementTarget,
        path: Option<&str>,
    ) -> Result<ExtensionSetReference, AdminError> {
        let reference = self.reference()?.ok_or_else(key_denied)?;
        let grants = self
            .store
            .key_plugin_page_access(key, Some(target), path)
            .await
            .map_err(|error| map_store_error(error, "plugin page access"))?;
        if !grants.iter().any(
            |KeyPluginPageAccess {
                 target: current,
                 read_paths,
             }| {
                current == target
                    && path.is_none_or(|path| read_paths.iter().any(|allowed| allowed == path))
            },
        ) {
            return Err(key_denied());
        }
        Ok(reference)
    }

    pub async fn resource(
        &self,
        target: &PluginManagementTarget,
        path: &str,
        public: bool,
    ) -> Result<PluginManagementResponse, AdminError> {
        let reference = self.authorize(target).await?;
        self.runtime
            .resource(&reference, target, path, public)
            .await
    }

    pub async fn handle(
        &self,
        target: &PluginManagementTarget,
        request: PluginManagementRequest,
    ) -> Result<PluginManagementResponse, AdminError> {
        let reference = self.authorize(target).await?;
        self.runtime.handle(&reference, target, request).await
    }

    fn reference(&self) -> Result<Option<ExtensionSetReference>, AdminError> {
        self.published
            .acquire()
            .map(|snapshot| snapshot.extensions().cloned())
            .map_err(|_| AdminError::unavailable("插件发布视图暂不可用"))
    }

    async fn authorize(
        &self,
        target: &PluginManagementTarget,
    ) -> Result<ExtensionSetReference, AdminError> {
        let reference = self
            .reference()?
            .ok_or_else(|| AdminError::not_found("插件管理扩展不存在"))?;
        let current = self
            .store
            .management_target_is_current(target)
            .await
            .map_err(|_| AdminError::unavailable("无法复核插件管理授权"))?;
        if !current {
            return Err(AdminError::conflict("插件版本或授权已变化，请刷新页面"));
        }
        Ok(reference)
    }
}

fn matches(instance: &PluginInstance, target: &PluginManagementTarget) -> bool {
    instance.enabled
        && instance.trusted_process
        && instance.id == target.instance_id
        && instance.artifact_sha256 == target.artifact_sha256
        && instance.revision.get() == target.revision
}

fn require_admin(context: &AdminRequestContext) -> Result<(), AdminError> {
    match &context.principal {
        AdminPrincipal::Session { .. } | AdminPrincipal::ApiKey => Ok(()),
        AdminPrincipal::Plugin { .. } => Err(AdminError::new(
            AdminErrorKind::Forbidden,
            "当前身份无权管理插件页面授权",
        )),
    }
}

fn key_denied() -> AdminError {
    AdminError::new(AdminErrorKind::Forbidden, "当前密钥无权访问插件页面")
}
