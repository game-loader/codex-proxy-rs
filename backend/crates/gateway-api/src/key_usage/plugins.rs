//! Key 插件扩展的会话鉴权、固定目标与浏览器响应隔离

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{Path, Request, State, rejection::PathRejection},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use gateway_admin::model::{
    auth::SessionSubject,
    plugins::management::{PluginManagementResponse, PluginManagementTarget, is_key_json},
};
use gateway_core::policy::ClientApiKeyId;
use serde::Deserialize;

use crate::{
    SessionState,
    admin::{AdminEnvelope, AdminError, AdminQuery, AdminResponse, wire::map_admin_service_error},
    session,
};

pub(super) fn router<S: SessionState + Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/api/key-usage/plugins/extensions", get(views::<S>))
        .route(
            "/api/key-usage/plugins/extensions/{instanceId}/{artifactSha256}/{revision}/resources/{*path}",
            get(resource::<S>),
        )
        .route(
            "/api/key-usage/plugins/extensions/{instanceId}/{artifactSha256}/{revision}/api/{*path}",
            get(read::<S>),
        )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtensionPath {
    instance_id: String,
    artifact_sha256: String,
    revision: u64,
    path: String,
}

impl ExtensionPath {
    fn into_parts(self) -> (PluginManagementTarget, String) {
        (
            PluginManagementTarget {
                instance_id: self.instance_id,
                artifact_sha256: self.artifact_sha256,
                revision: self.revision,
            },
            self.path,
        )
    }
}

async fn key<S: SessionState>(
    state: &S,
    headers: &HeaderMap,
) -> Result<ClientApiKeyId, AdminError> {
    match state
        .admin_services()
        .auth()
        .session(session::value(headers).as_deref())
        .await
        .map_err(map_admin_service_error)?
        .map(|session| session.subject)
    {
        Some(SessionSubject::Key { client_key_id }) => Ok(client_key_id),
        Some(SessionSubject::Admin { .. }) => Err(AdminError::forbidden()),
        None => Err(AdminError::session_required()),
    }
}

async fn views<S: SessionState + Send + Sync>(
    State(state): State<S>,
    headers: HeaderMap,
    AdminQuery(_): AdminQuery<super::query::EmptyQuery>,
) -> Result<impl IntoResponse, AdminError> {
    let id = key(&state, &headers).await?;
    let views = state
        .admin_services()
        .plugin_management()
        .key_views(&id)
        .await
        .map_err(map_admin_service_error)?;
    Ok(AdminResponse::new(StatusCode::OK, AdminEnvelope::ok(views)))
}

async fn resource<S: SessionState + Send + Sync>(
    State(state): State<S>,
    path: Result<Path<ExtensionPath>, PathRejection>,
    request: Request,
) -> Result<Response, AdminError> {
    let id = key(&state, request.headers()).await?;
    let (target, path) = extract_path(path)?;
    let fetch = match request.headers().get("sec-fetch-dest") {
        Some(destination) => destination == "empty",
        // 非安全上下文可能没有 Fetch Metadata，桥可显式声明自己读取字节
        None => request
            .headers()
            .get(header::ACCEPT)
            .is_some_and(|value| value == "application/vnd.cpr.plugin-resource"),
    };
    validate_get(request).await?;
    let result = state
        .admin_services()
        .plugin_management()
        .key_resource(&id, &target, &path)
        .await
        .map_err(map_admin_service_error)?;
    if result.status != 200 {
        return Err(AdminError::bad_gateway());
    }
    // 只为脚本 fetch 提供注册 MIME，防止顶层导航和 script/worker 等直接消费活性资源
    let content_type = if fetch {
        HeaderValue::from_str(&result.content_type).map_err(|_| AdminError::bad_gateway())?
    } else {
        HeaderValue::from_static("application/octet-stream")
    };
    let mut response = safe_response(result, content_type)?;
    response.headers_mut().insert(
        header::VARY,
        HeaderValue::from_static("sec-fetch-dest, accept"),
    );
    if !fetch {
        response.headers_mut().insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment"),
        );
    }
    Ok(response)
}

async fn read<S: SessionState + Send + Sync>(
    State(state): State<S>,
    path: Result<Path<ExtensionPath>, PathRejection>,
    request: Request,
) -> Result<Response, AdminError> {
    let id = key(&state, request.headers()).await?;
    let (target, path) = extract_path(path)?;
    let query = request.uri().query().unwrap_or_default().to_owned();
    validate_get(request).await?;
    let result = state
        .admin_services()
        .plugin_management()
        .key_read(&id, &target, path, query)
        .await
        .map_err(map_admin_service_error)?;
    if !is_key_json(&result.content_type)
        || !(200..=599).contains(&result.status)
        || (300..400).contains(&result.status)
        || if matches!(result.status, 204 | 205) {
            !result.body.is_empty()
        } else {
            serde_json::from_slice::<serde::de::IgnoredAny>(&result.body).is_err()
        }
    {
        return Err(AdminError::bad_gateway());
    }
    safe_response(result, HeaderValue::from_static("application/json"))
}

fn extract_path(
    path: Result<Path<ExtensionPath>, PathRejection>,
) -> Result<(PluginManagementTarget, String), AdminError> {
    path.map(|Path(path)| path.into_parts())
        .map_err(|_| AdminError::bad_request("插件页面目标无效"))
}

async fn validate_get(request: Request) -> Result<(), AdminError> {
    // Axum 为 GET 自动提供 HEAD，此处只允许授权中列出的读取方法
    if request.method() != Method::GET {
        return Err(AdminError::method_not_allowed());
    }
    if to_bytes(request.into_body(), 0).await.is_err() {
        return Err(AdminError::bad_request("插件读取请求不接受正文"));
    }
    Ok(())
}

fn safe_response(
    result: PluginManagementResponse,
    content_type: HeaderValue,
) -> Result<Response, AdminError> {
    if result.body.len() > 1024 * 1024 {
        return Err(AdminError::bad_gateway());
    }
    let mut response = Response::new(Body::from(Bytes::from_owner(result.body)));
    *response.status_mut() =
        StatusCode::from_u16(result.status).map_err(|_| AdminError::bad_gateway())?;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type);
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox; default-src 'none'; frame-ancestors 'none'"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert("x-cpr-plugin-response", HeaderValue::from_static("1"));
    Ok(response)
}
