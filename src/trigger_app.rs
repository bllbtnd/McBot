use crate::Error;
use poise::serenity_prelude::StatusCode;
use reqwest::{Client, Method};
use serde::{Deserialize, Serialize};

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
            http: Client::new(),
            base_url,
            api_key,
        }
    }

    pub async fn status(&self) -> Result<ApiReply<ServerStatus>, Error> {
        let (status, body) = self.request(Method::GET, "/api/status", None).await?;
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
        let (status, body) = self.request(Method::POST, "/api/redeploy", None).await?;

        Ok(ApiReply {
            status,
            data: None,
            message: response_message(&body),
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
        let (status, body) = self
            .request(Method::POST, "/api/announce", Some(body))
            .await?;
        let message = response_message(&body);
        let data = (status == StatusCode::OK).then_some(body);

        Ok(ApiReply {
            status,
            data,
            message,
        })
    }

    async fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<(StatusCode, serde_json::Value), Error> {
        let url = format!("{}{}", self.base_url.trim_end_matches('/'), path);
        let request = self.http.request(method, url).bearer_auth(&self.api_key);
        let request = match body {
            Some(body) => request.json(&body),
            None => request,
        };
        let response = request.send().await?;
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

#[cfg(test)]
mod tests {
    use super::AnnouncementRequest;

    #[test]
    fn announcement_json_omits_unspecified_color() {
        let request = AnnouncementRequest {
            username: "Alex",
            message: "Hello",
            color: None,
        };
        let value = serde_json::to_value(request).unwrap();

        assert_eq!(value["username"], "Alex");
        assert_eq!(value["message"], "Hello");
        assert!(value.get("color").is_none());
    }
}
