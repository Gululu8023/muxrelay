//! Provider 私有的短期资源快照；版本更新不延长创建时的过期时间。

use std::fmt;

use super::{ProviderStoreError, ProviderStoreErrorKind};

/// 禁止写入认证凭据或原始媒体内容；Provider 负责清理终态不再需要的临时引用。
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderEphemeralResource {
    revision: String,
    payload: String,
}

impl ProviderEphemeralResource {
    pub fn new(revision: String, payload: String) -> Result<Self, ProviderStoreError> {
        if revision.len() != 32
            || !revision.bytes().all(|byte| byte.is_ascii_hexdigit())
            || payload.is_empty()
            || payload.len() > 128 * 1024
        {
            return Err(ProviderStoreError::new(
                ProviderStoreErrorKind::InvalidData,
                "validate provider ephemeral resource",
            ));
        }
        Ok(Self { revision, payload })
    }

    #[must_use]
    pub fn revision(&self) -> &str {
        &self.revision
    }

    #[must_use]
    pub fn payload(&self) -> &str {
        &self.payload
    }
}

impl fmt::Debug for ProviderEphemeralResource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProviderEphemeralResource([OPAQUE])")
    }
}
