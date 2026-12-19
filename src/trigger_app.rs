use crate::Error;
use poise::serenity_prelude::StatusCode;
use reqwest::{Client, Method};
use serde::Deserialize;

pub struct TriggerApp {
    http: Client,
    base_url: String,
    api_key: String,
}

pub struct ApiReply<T> {
    pub status: StatusCode,
    pub data: Option<T>,
    pub message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    online: bool,
    latency_ms: Option<u64>,
    players: Vec<String>,
}

impl TriggerApp {
    pub fn new(base_url: String, api_key: String) -> Self {
        Self {
            http: Client::new(),
            base_url,
            api_key,
        }
    }

    pub async fn status(&self) -> Result<ApiReply<ServerStatus>, Error> {
        let (status, body) = self.request(Method::GET, "/api/status").await?;
        let message = response_message(&body);
        let data = if status == StatusCode::OK {
            Some(serde_json::from_value(body)?)
        } else {
            None
        };

        Ok(ApiReply {
            status,
            data,
            message,
        })
    }

    pub async fn redeploy(&self) -> Result<ApiReply<()>, Error> {
        let (status, body) = self.request(Method::POST, "/api/redeploy").await?;

        Ok(ApiReply {
            status,
            data: None,
            message: response_message(&body),
        })
    }

    async fn request(
        &self,
        method: Method,
        path: &str,
    ) -> Result<(StatusCode, serde_json::Value), Error> {
        let url = format!("{}{}", self.base_url.trim_end_matches('/'), path);
        let response = self
            .http
            .request(method, url)
            .bearer_auth(&self.api_key)
            .send()
            .await?;
        let status = response.status();
        let body = response.json().await?;

        Ok((status, body))
    }
}

pub fn format_status_message(status: &ServerStatus) -> String {
    if !status.online {
        return "Server is **offline**.".to_string();
    }

    let latency = status
        .latency_ms
        .map(|milliseconds| format!("{milliseconds}ms"))
        .unwrap_or_else(|| "n/a".to_string());
    let players = if status.players.is_empty() {
        "none".to_string()
    } else {
        status.players.join(", ")
    };

    format!(
        "Server is **online** ({latency}) - Players ({}): {players}",
        status.players.len()
    )
}

fn response_message(body: &serde_json::Value) -> String {
    body["message"]
        .as_str()
        .unwrap_or("No message returned by trigger app.")
        .to_string()
}
