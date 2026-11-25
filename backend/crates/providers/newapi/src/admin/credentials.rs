//! 中转账号的凭据文档、名称和持久化错误转换

use gateway_admin::{
    model::provider_credentials::ProviderDocument,
    ports::provider::{ProviderAdminError, ProviderAdminErrorKind},
};
use gateway_core::{account::OpaqueProviderData, error::StoreErrorKind};

use crate::credential::NewApiCredential;
use crate::provider::catalog::CatalogError;

const MAX_NAME_CHARS: usize = 128;

pub(super) fn account_name(
    name: &str,
    credential: &NewApiCredential,
) -> Result<String, ProviderAdminError> {
    let name = name.trim();
    let name = if name.is_empty() {
        url::Url::parse(&credential.base_url)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| "new-api".to_owned())
    } else {
        name.to_owned()
    };
    if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(error(ProviderAdminErrorKind::Invalid).with_public_message("账号名称不合法"));
    }
    Ok(name)
}

pub(super) fn document_of(credential: NewApiCredential) -> ProviderDocument {
    ProviderDocument::new(OpaqueProviderData::new(credential.into_document()))
}

pub(super) fn error(kind: ProviderAdminErrorKind) -> ProviderAdminError {
    ProviderAdminError::new(kind)
}

pub(super) fn map_store_error(source: gateway_core::error::StoreError) -> ProviderAdminError {
    error(match source.kind() {
        StoreErrorKind::Conflict => ProviderAdminErrorKind::Conflict,
        StoreErrorKind::InvalidData | StoreErrorKind::InvalidState => {
            ProviderAdminErrorKind::NotFound
        }
        StoreErrorKind::Unavailable => ProviderAdminErrorKind::Unavailable,
        _ => ProviderAdminErrorKind::Internal,
    })
    .with_source(source)
}

pub(super) fn map_catalog_error(source: CatalogError) -> ProviderAdminError {
    match source {
        CatalogError::Store => error(ProviderAdminErrorKind::Unavailable),
        CatalogError::Upstream | CatalogError::Empty => error(ProviderAdminErrorKind::BadGateway)
            .with_public_message("无法读取上游模型列表，请检查地址和 API Key"),
    }
}
