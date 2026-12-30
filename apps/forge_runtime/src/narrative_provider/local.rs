//! Optional OpenAI-compatible completion endpoint on literal IPv4 loopback.
//! No Studio profile, credential, proxy, DNS resolution or redirect is used.
use super::{Cancellation, Capability, MAX_REPLY_BYTES, Request};
use reqwest::{blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    time::{Duration, Instant},
};

const MAX_LINE: usize = 1024;
const MAX_CHOICES: usize = 3;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChoicePrompt {
    choices: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    choice: String,
}
#[derive(Serialize)]
struct BrokerReply<'a> {
    id: forge_core::CommandId,
    capability: Capability,
    text: &'a str,
}

/// A player-selected port and model. Construction never contacts the service.
pub struct LocalTransport {
    endpoint: String,
    model: String,
    client: Client,
}

impl LocalTransport {
    #[must_use]
    pub fn new(port: u16, model: &str) -> Option<Self> {
        if port == 0 || !valid_model(model) {
            return None;
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_millis(750))
            .timeout(Duration::from_millis(u64::from(
                forge_gameplay::VILLAGE_REPLY_TIMEOUT_MS,
            )))
            .build()
            .ok()?;
        Some(Self {
            endpoint: format!("http://127.0.0.1:{port}/v1/chat/completions"),
            model: model.into(),
            client,
        })
    }

    /// One bounded request only after the broker accepts it. The caller must
    /// construct choices from the domain's public projection and revalidate the reply.
    #[must_use]
    pub fn request(&mut self, request: &Request, cancel: &Cancellation) -> Option<Vec<u8>> {
        let choices = choices(request)?;
        if cancel.is_cancelled() {
            return None;
        }
        let timeout = request
            .deadline
            .checked_duration_since(Instant::now())?
            .min(Duration::from_millis(u64::from(
                forge_gameplay::VILLAGE_REPLY_TIMEOUT_MS,
            )));
        if timeout.is_zero() {
            return None;
        }
        let payload = serde_json::json!({
            "model": self.model, "stream": false, "temperature": 0, "max_tokens": 128,
            "messages": [
                {"role":"system", "content":"Choose exactly one supplied choice. Return only a JSON object with one string field named choice. Do not invent facts."},
                {"role":"user", "content":serde_json::json!({"choices":choices}).to_string()}
            ]
        });
        if cancel.is_cancelled() {
            return None;
        }
        let payload = serde_json::to_vec(&payload).ok()?;
        if payload.len() > MAX_REPLY_BYTES {
            return None;
        }
        let response = self
            .client
            .post(&self.endpoint)
            .timeout(timeout)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(payload)
            .send()
            .ok()?;
        if !response.status().is_success() || cancel.is_cancelled() {
            return None;
        }
        if response
            .content_length()
            .is_some_and(|len| len > MAX_REPLY_BYTES as u64)
        {
            return None;
        }
        let mut bytes = Vec::new();
        response
            .take((MAX_REPLY_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > MAX_REPLY_BYTES
            || cancel.is_cancelled()
            || Instant::now() >= request.deadline
        {
            return None;
        }
        let envelope: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
        let text = envelope
            .get("choices")?
            .as_array()?
            .first()?
            .get("message")?
            .get("content")?
            .as_str()?;
        let choice: Choice = serde_json::from_str(text).ok()?;
        if !choices.contains(&choice.choice) {
            return None;
        }
        serde_json::to_vec(&BrokerReply {
            id: request.id,
            capability: request.capability,
            text: &choice.choice,
        })
        .ok()
    }
}

fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 128
        && model
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b':' | b'.' | b'_' | b'-'))
}
fn choices(request: &Request) -> Option<Vec<String>> {
    if !matches!(
        request.capability,
        Capability::VillageIntent | Capability::VillageWording
    ) || request.authored_hint.len() > MAX_LINE
    {
        return None;
    }
    let prompt: ChoicePrompt = serde_json::from_str(&request.authored_hint).ok()?;
    if prompt.choices.is_empty()
        || prompt.choices.len() > MAX_CHOICES
        || prompt.choices.iter().any(|text| {
            text.trim().is_empty() || text.len() > 240 || text.chars().any(char::is_control)
        })
    {
        return None;
    }
    Some(prompt.choices)
}

#[cfg(test)]
mod tests {
    use super::super::Context;
    use super::*;
    use forge_core::{CommandId, EntityId};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::{Arc, atomic::AtomicBool},
        thread,
    };
    fn request(hint: &str) -> Request {
        Request {
            id: CommandId::deterministic("local"),
            context: Context {
                player: EntityId::deterministic("player"),
                speaker: EntityId::deterministic("speaker"),
                presence: 1,
                revision: 1,
            },
            capability: Capability::VillageIntent,
            language: "fr".into(),
            authored_hint: hint.into(),
            deadline: Instant::now() + Duration::from_millis(750),
        }
    }
    #[test]
    fn only_explicit_bounded_choices_and_models_are_admitted() {
        assert!(LocalTransport::new(0, "local").is_none());
        for invalid in ["", "hello world", "bad\nmodel", "模型"] {
            assert!(LocalTransport::new(1234, invalid).is_none());
        }
        assert!(LocalTransport::new(1234, "local/model:1").is_some());
        for bad in [
            r#"{"choices":[]}"#,
            r#"{"choices":["a"],"secret":"x"}"#,
            r#"{"choices":["a","b","c","d"]}"#,
        ] {
            assert!(choices(&request(bad)).is_none());
        }
        let mut other = request(r#"{"choices":["report"]}"#);
        other.capability = Capability::RephraseHint;
        assert!(choices(&other).is_none());
    }
    #[test]
    fn synthetic_loopback_completion_returns_only_selected_choice() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut data = Vec::new();
            let mut b = [0_u8; 1];
            while !data.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut b).unwrap();
                data.push(b[0]);
                assert!(data.len() < 8192);
            }
            let headers = String::from_utf8(data).unwrap();
            assert!(headers.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
            assert!(!headers.to_ascii_lowercase().contains("authorization:"));
            let len: usize = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(str::trim)
                        .and_then(|v| v.parse().ok())
                })
                .unwrap();
            assert!(len < 8192);
            let mut body = vec![0; len];
            stream.read_exact(&mut body).unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["model"], "sample-model");
            assert_eq!(body["stream"], false);
            let sent: serde_json::Value =
                serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
            assert_eq!(sent, serde_json::json!({"choices":["report","warn"]}));
            let result =
                serde_json::json!({"choices":[{"message":{"content":"{\"choice\":\"warn\"}"}}]})
                    .to_string();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", result.len(), result).unwrap();
        });
        let cancel = Cancellation(Arc::new(AtomicBool::new(false)));
        let result = LocalTransport::new(port, "sample-model")
            .unwrap()
            .request(&request(r#"{"choices":["report","warn"]}"#), &cancel)
            .unwrap();
        let result: serde_json::Value = serde_json::from_slice(&result).unwrap();
        assert_eq!(result["text"], "warn");
        server.join().unwrap();
    }

    #[test]
    fn refuses_redirect_unlisted_reply_and_cancelled_request() {
        fn serve(status: &str, body: &str) -> (u16, thread::JoinHandle<()>) {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let status = status.to_owned();
            let body = body.to_owned();
            let worker = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut header = Vec::new();
                let mut byte = [0_u8; 1];
                while !header.ends_with(b"\r\n\r\n") {
                    stream.read_exact(&mut byte).unwrap();
                    header.push(byte[0]);
                    assert!(header.len() < 8192);
                }
                let headers = String::from_utf8(header).unwrap();
                let len: usize = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(str::trim)
                            .and_then(|v| v.parse().ok())
                    })
                    .unwrap();
                assert!(len < 8192);
                let mut input = vec![0; len];
                stream.read_exact(&mut input).unwrap();
                write!(stream, "HTTP/1.1 {status}\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            (port, worker)
        }
        let cancel = Cancellation(Arc::new(AtomicBool::new(false)));
        for (status, body) in [
            ("302 Found", ""),
            (
                "200 OK",
                r#"{"choices":[{"message":{"content":"{\"choice\":\"invented\"}"}}]}"#,
            ),
        ] {
            let (port, server) = serve(status, body);
            assert!(
                LocalTransport::new(port, "sample-model")
                    .unwrap()
                    .request(&request(r#"{"choices":["report"]}"#), &cancel)
                    .is_none()
            );
            server.join().unwrap();
        }
        let cancelled = Cancellation(Arc::new(AtomicBool::new(true)));
        assert!(
            LocalTransport::new(1, "sample-model")
                .unwrap()
                .request(&request(r#"{"choices":["report"]}"#), &cancelled)
                .is_none()
        );
    }
}
