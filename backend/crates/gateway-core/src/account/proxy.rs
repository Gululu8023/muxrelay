//! 账号出站代理连接与容量配置，诊断及普通管理投影不暴露凭据

use std::fmt;
use url::{Position, Url};

use crate::upstream::ProxyEndpoint;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct OutboundProxy {
    url: Url,
    max_websocket_connections: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid outbound proxy; expected http, https, socks5 or socks5h URL with a host and port")]
pub struct InvalidOutboundProxy;

impl OutboundProxy {
    pub fn parse(value: &str) -> Result<Self, InvalidOutboundProxy> {
        if value.len() > 4096 || value.chars().any(char::is_control) {
            return Err(InvalidOutboundProxy);
        }
        let url = Url::parse(value).map_err(|_| InvalidOutboundProxy)?;
        if !matches!(url.scheme(), "http" | "https" | "socks5" | "socks5h")
            || url.host_str().is_none()
            || url.port_or_known_default().is_none_or(|port| port == 0)
            || !matches!(url.path(), "" | "/")
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(InvalidOutboundProxy);
        }
        Ok(Self {
            url,
            max_websocket_connections: 0,
        })
    }

    /// 此出口的上游 WebSocket 容量，零值表示不限制
    #[must_use]
    pub fn with_max_websocket_connections(mut self, limit: u32) -> Self {
        self.max_websocket_connections = limit;
        self
    }

    #[must_use]
    pub const fn max_websocket_connections(&self) -> u32 {
        self.max_websocket_connections
    }

    #[must_use]
    pub fn expose_url(&self) -> &str {
        self.url.as_str()
    }

    /// 只替换出口，保留原始编码的认证；凭据不需要经管理端回传。
    pub fn with_authentication_from(
        mut self,
        current: &Self,
    ) -> Result<Self, InvalidOutboundProxy> {
        if !self.url.username().is_empty() || self.url.password().is_some() {
            return Err(InvalidOutboundProxy);
        }
        // 重新解析允许 HTTP 与 SOCKS 之间切换；Url::set_scheme 不允许跨 URL 类型切换。
        let authentication = &current.url[Position::BeforeUsername..Position::BeforeHost];
        let endpoint = &self.url[Position::BeforeHost..];
        self.url = Url::parse(&format!(
            "{}://{authentication}{endpoint}",
            self.url.scheme()
        ))
        .map_err(|_| InvalidOutboundProxy)?;
        Ok(self)
    }

    #[must_use]
    pub fn dial_endpoint(&self) -> ProxyEndpoint {
        ProxyEndpoint::new(
            self.url.host_str().expect("validated proxy host"),
            self.url
                .port_or_known_default()
                .expect("validated proxy port"),
        )
    }

    #[must_use]
    pub fn matches_endpoint(&self, endpoint: &ProxyEndpoint) -> bool {
        endpoint.matches(
            self.url.host_str().expect("validated proxy host"),
            self.url
                .port_or_known_default()
                .expect("validated proxy port"),
        )
    }

    #[must_use]
    pub fn endpoint(&self) -> String {
        let mut url = self.url.clone();
        let _ = url.set_username("");
        let _ = url.set_password(None);
        url.to_string()
    }
}

impl fmt::Debug for OutboundProxy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("OutboundProxy(<redacted>)")
    }
}
