//! 原生出站 HTTP 请求构造。
use super::client::{CodexBackendClient, CodexClientError, CodexClientResult};
use bytes::Bytes;
use reqwest::header::HeaderMap;

impl CodexBackendClient {
    pub(super) async fn prepare_http_request(
        &self,
        endpoint: String,
        headers: HeaderMap,
        body: Bytes,
    ) -> CodexClientResult<reqwest::Request> {
        self.client
            .post(endpoint)
            .headers(headers)
            .body(body)
            .build()
            .map_err(CodexClientError::Http)
    }
}
