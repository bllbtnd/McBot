//! Shared authenticated HTTP helpers for JSON APIs.

use crate::Error;
use reqwest::{Client, Method, StatusCode};
use serde_json::Value;

pub(crate) struct AuthenticatedHttpClient {
    client: Client,
    base_url: String,
    api_key: String,
}

pub(crate) struct JsonApiResponse {
    pub status: StatusCode,
    pub body: Value,
}

impl AuthenticatedHttpClient {
    pub(crate) fn new(base_url: String, api_key: String) -> Self {
        Self {
            client: Client::new(),
            base_url,
            api_key,
        }
    }

    pub(crate) async fn get(&self, path: &str) -> Result<JsonApiResponse, Error> {
        self.send(Method::GET, path, None, false).await
    }

    pub(crate) async fn post(&self, path: &str) -> Result<JsonApiResponse, Error> {
        self.send(Method::POST, path, None, false).await
    }

    pub(crate) async fn post_json(
        &self,
        path: &str,
        body: Value,
    ) -> Result<JsonApiResponse, Error> {
        self.send(Method::POST, path, Some(body), false).await
    }

    pub(crate) async fn post_json_with_api_key(
        &self,
        path: &str,
        body: Value,
    ) -> Result<JsonApiResponse, Error> {
        self.send(Method::POST, path, Some(body), true).await
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        use_api_key_header: bool,
    ) -> Result<JsonApiResponse, Error> {
        let url = format!("{}{}", self.base_url.trim_end_matches('/'), path);
        let mut request = self.client.request(method, url);
        request = if use_api_key_header {
            request.header("x-api-key", &self.api_key)
        } else {
            request.bearer_auth(&self.api_key)
        };
        if let Some(json_body) = body {
            request = request.json(&json_body);
        }

        let response = request.send().await?;
        let status = response.status();
        let bytes = response.bytes().await?;
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)?
        };

        Ok(JsonApiResponse { status, body })
    }
}
