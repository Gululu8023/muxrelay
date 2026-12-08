//! 管理安全事件只采信显式配置的代理，连接对端始终单独保留。

use axum::http::HeaderMap;
use gateway_admin::model::auth::AuthRequestSource;
use std::net::IpAddr;

#[derive(Clone)]
pub(crate) struct ClientAddresses {
    networks: Vec<(IpAddr, u8)>,
    header: String,
}

impl ClientAddresses {
    pub fn parse(networks: &[String], header: &str) -> Result<Self, crate::ApiConfigError> {
        if !matches!(header, "x-forwarded-for" | "x-real-ip" | "cf-connecting-ip") {
            return Err(crate::ApiConfigError::InvalidTrustedProxy);
        }
        let networks = networks
            .iter()
            .map(|value| {
                let (address, prefix) = value
                    .split_once('/')
                    .map_or((value.as_str(), None), |(address, prefix)| {
                        (address, Some(prefix))
                    });
                let address: IpAddr = address
                    .parse()
                    .map_err(|_| crate::ApiConfigError::InvalidTrustedProxy)?;
                let bits = if address.is_ipv4() { 32 } else { 128 };
                let prefix = prefix
                    .map_or(Ok(bits), str::parse::<u8>)
                    .map_err(|_| crate::ApiConfigError::InvalidTrustedProxy)?;
                if prefix > bits {
                    return Err(crate::ApiConfigError::InvalidTrustedProxy);
                }
                Ok((address, prefix))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            networks,
            header: header.to_owned(),
        })
    }

    fn trusted(&self, address: IpAddr) -> bool {
        let address = address.to_canonical();
        self.networks
            .iter()
            .any(|(network, prefix)| match (network, address) {
                (IpAddr::V4(network), IpAddr::V4(address)) => {
                    let mask = u32::MAX.checked_shl(32 - u32::from(*prefix)).unwrap_or(0);
                    u32::from(*network) & mask == u32::from(address) & mask
                }
                (IpAddr::V6(network), IpAddr::V6(address)) => {
                    let mask = u128::MAX.checked_shl(128 - u32::from(*prefix)).unwrap_or(0);
                    u128::from(*network) & mask == u128::from(address) & mask
                }
                _ => false,
            })
    }

    pub fn resolve(&self, headers: &HeaderMap, peer: IpAddr) -> AuthRequestSource {
        let mut source = AuthRequestSource::direct(peer);
        if !self.trusted(peer) {
            return source;
        }
        let Some(raw) = headers
            .get(&self.header)
            .and_then(|value| value.to_str().ok())
        else {
            return source;
        };
        // 从靠近本服务的一端逐跳剥离可信代理；首个不可信地址就是边界，不能取任意最左公网地址。
        // 头格式错误或重复时不部分采信，仍保留可验证的连接地址。
        if headers.get_all(&self.header).iter().count() != 1 {
            return source;
        }
        let Ok(addresses) = raw
            .split(',')
            .map(|value| value.trim().parse::<IpAddr>())
            .collect::<Result<Vec<_>, _>>()
        else {
            return source;
        };
        if self.header != "x-forwarded-for" && addresses.len() != 1 {
            return source;
        }
        let mut client = peer;
        for address in addresses.into_iter().rev() {
            if !self.trusted(client) {
                break;
            }
            client = address;
        }
        source.client_ip = client;
        source.ip_source.clone_from(&self.header);
        source
    }
}
