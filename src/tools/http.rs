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
        self.send(Method::GET, path, None).await
    }

    pub(crate) async fn post(&self, path: &str) -> Result<JsonApiResponse, Error> {
        self.send(Method::POST, path, None).await
    }

    pub(crate) async fn post_json(
        &self,
        path: &str,
        body: Value,
    ) -> Result<JsonApiResponse, Error> {
        self.send(Method::POST, path, Some(body)).await
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<JsonApiResponse, Error> {
        let url = format!("{}{}", self.base_url.trim_end_matches('/'), path);
        let mut request = self.client.request(method, url).bearer_auth(&self.api_key);
        if let Some(json_body) = body {
            request = request.json(&json_body);
        }

        let response = request.send().await?;
        let status = response.status();
        let body = response.json().await?;

        Ok(JsonApiResponse { status, body })
    }
}
