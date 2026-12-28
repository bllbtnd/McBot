//! Sends authenticated HTTP requests to the Minecraft trigger app.

use crate::{Error, tools::http::AuthenticatedHttpClient};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

pub struct TriggerApp {
    http_api: AuthenticatedHttpClient,
}

pub struct ApiReply<T> {
    pub status: StatusCode,
    pub data: Option<T>,
    pub message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub online: bool,
    pub latency_ms: Option<u64>,
    pub players: Vec<String>,
}

#[derive(Serialize)]
struct AnnouncementRequest<'a> {
    username: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<&'a str>,
}

impl TriggerApp {
    pub fn new(base_url: String, api_key: String) -> Self {
        Self {
            http_api: AuthenticatedHttpClient::new(base_url, api_key),
        }
    }

    pub async fn status(&self) -> Result<ApiReply<ServerStatus>, Error> {
        let response = self.http_api.get("/api/status").await?;
        let message = response_message(&response.body);
        let data = if response.status == StatusCode::OK {
            Some(serde_json::from_value(response.body)?)
        } else {
            None
        };

        Ok(ApiReply {
            status: response.status,
            data,
            message,
        })
    }

    pub async fn redeploy(&self) -> Result<ApiReply<()>, Error> {
        let response = self.http_api.post("/api/redeploy").await?;

        Ok(ApiReply {
            status: response.status,
            data: None,
            message: response_message(&response.body),
        })
    }

    pub async fn announce(
        &self,
        username: &str,
        message: &str,
        color: Option<&str>,
    ) -> Result<ApiReply<serde_json::Value>, Error> {
        let body = serde_json::to_value(AnnouncementRequest {
            username,
            message,
            color,
        })?;
        let response = self.http_api.post_json("/api/announce", body).await?;
        let message = response_message(&response.body);
        let data = (response.status == StatusCode::OK).then_some(response.body);

        Ok(ApiReply {
            status: response.status,
            data,
            message,
        })
    }

    pub async fn whitelist(&self, username: &str) -> Result<ApiReply<()>, Error> {
        let response = self
            .http_api
            .post_json_with_api_key("/api/whitelist", serde_json::json!({"user": username}))
            .await?;

        Ok(ApiReply {
            status: response.status,
            data: None,
            message: response_message(&response.body),
        })
    }

    pub async fn remove_from_whitelist(&self, username: &str) -> Result<ApiReply<()>, Error> {
        let response = self
            .http_api
            .post_json_with_api_key(
                "/api/whitelist/remove",
                serde_json::json!({"user": username}),
            )
            .await?;

        Ok(ApiReply {
            status: response.status,
            data: None,
            message: response_message(&response.body),
        })
    }
}

fn response_message(body: &serde_json::Value) -> String {
    body["message"]
        .as_str()
        .unwrap_or("No message returned by trigger app.")
        .to_string()
}

#[cfg(test)]
#[path = "../tests/unit/trigger_app.rs"]
mod tests;
