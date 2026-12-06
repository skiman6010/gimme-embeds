use crate::commands::{ChatPreferences, InstagramDomainChoice};
use std::{collections::HashMap, fs, io::ErrorKind, path::Path, sync::Arc, time::Duration};
use teloxide::{
    payloads::SendMessage,
    requests::{JsonRequest, Request, ResponseResult},
    types::Message,
    RequestError,
};
use tokio::sync::RwLock;

pub type PreferencesStore = Arc<RwLock<HashMap<i64, ChatPreferences>>>;

const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_millis(500),
    Duration::from_secs(1),
];

pub async fn send_message_with_retry(request: JsonRequest<SendMessage>) -> ResponseResult<Message> {
    let mut retries = RETRY_DELAYS.into_iter().enumerate();

    loop {
        match request.send_ref().await {
            Ok(message) => return Ok(message),
            Err(RequestError::Network(error)) => {
                let Some((attempt, delay)) = retries.next() else {
                    return Err(RequestError::Network(error));
                };

                let mut sanitized_error = error.to_string();
                if let Some(url) = error.url() {
                    sanitized_error = sanitized_error.replace(url.as_str(), "<redacted URL>");
                }
                log::warn!(
                    "Telegram SendMessage attempt {} failed: {}; retrying in {} ms",
                    attempt + 1,
                    sanitized_error,
                    delay.as_millis()
                );
                tokio::time::sleep(delay).await;
            }
            Err(error) => return Err(error),
        }
    }
}

pub async fn get_preferences(store: &PreferencesStore, chat_id: i64) -> ChatPreferences {
    if let Some(&prefs) = store.read().await.get(&chat_id) {
        return prefs;
    }
    let prefs = load_preferences(chat_id);
    *store.write().await.entry(chat_id).or_insert(prefs)
}

pub fn save_preferences(chat_id: i64, preferences: &ChatPreferences) -> std::io::Result<()> {
    let dir = Path::new("preferences");
    fs::create_dir_all(dir)?;
    let target = dir.join(format!("{chat_id}.json"));
    let tmp = dir.join(format!("{chat_id}.json.tmp"));
    let json = serde_json::to_string(preferences).map_err(std::io::Error::other)?;
    if let Err(err) = fs::write(&tmp, json).and_then(|()| fs::rename(&tmp, &target)) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn load_preferences(chat_id: i64) -> ChatPreferences {
    let filename = format!("preferences/{chat_id}.json");
    let defaults = || ChatPreferences {
        embed_twitter: true,
        embed_tiktok: true,
        embed_instagram: true,
        embed_x: true,
        instagram_domain: InstagramDomainChoice::Kkinstagram,
    };
    match fs::read_to_string(&filename) {
        Ok(json) => serde_json::from_str(&json).unwrap_or_else(|err| {
            log::warn!("Failed to parse {filename}: {err}; using defaults");
            defaults()
        }),
        Err(err) if err.kind() == ErrorKind::NotFound => defaults(),
        Err(err) => {
            log::warn!("Failed to read {filename}: {err}; using defaults");
            defaults()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teloxide::{
        payloads::SendMessageSetters,
        requests::Requester,
        types::{ChatId, MessageId, ReplyParameters},
        ApiError, Bot,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
        task::JoinHandle,
    };

    const SUCCESS_RESPONSE: &str = r#"{
        "ok": true,
        "result": {
            "message_id": 42,
            "date": 0,
            "chat": {"id": 1, "type": "private"},
            "text": "delivered"
        }
    }"#;
    const API_ERROR_RESPONSE: &str = r#"{
        "ok": false,
        "error_code": 400,
        "description": "Bad Request: chat not found"
    }"#;

    #[derive(Clone, Copy)]
    enum MockResponse {
        Disconnect,
        Json(&'static str),
    }

    async fn mock_bot(responses: Vec<MockResponse>) -> (Bot, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let bot = Bot::with_client("TEST_TOKEN", Default::default())
            .set_api_url(format!("http://{address}").parse().unwrap());
        let server = tokio::spawn(async move {
            let mut requests = Vec::new();

            for response in responses {
                let (mut socket, _) = listener.accept().await.unwrap();
                requests.push(read_request(&mut socket).await);

                match response {
                    MockResponse::Disconnect => socket.shutdown().await.unwrap(),
                    MockResponse::Json(body) => {
                        let response = format!(
                            "HTTP/1.1 200 OK\r\n\
                             Content-Type: application/json\r\n\
                             Content-Length: {}\r\n\
                             Connection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        socket.write_all(response.as_bytes()).await.unwrap();
                        socket.shutdown().await.unwrap();
                    }
                }
            }

            requests
        });

        (bot, server)
    }

    async fn read_request(stream: &mut TcpStream) -> String {
        let mut request = Vec::new();
        let mut expected_len = None;
        let mut buffer = [0; 1024];

        loop {
            if expected_len.is_none() {
                if let Some(headers_end) =
                    request.windows(4).position(|window| window == b"\r\n\r\n")
                {
                    let headers = std::str::from_utf8(&request[..headers_end]).unwrap();
                    let content_length = headers
                        .lines()
                        .find_map(|line| {
                            let (name, value) = line.split_once(':')?;
                            name.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    expected_len = Some(headers_end + 4 + content_length);
                }
            }

            if matches!(expected_len, Some(length) if request.len() >= length) {
                return String::from_utf8(request).unwrap();
            }

            let bytes_read = stream.read(&mut buffer).await.unwrap();
            assert_ne!(bytes_read, 0, "connection closed before request arrived");
            request.extend_from_slice(&buffer[..bytes_read]);
        }
    }

    fn request_body(request: &str) -> &str {
        request.split_once("\r\n\r\n").unwrap().1
    }

    #[tokio::test(start_paused = true)]
    async fn retries_two_network_failures_then_succeeds() {
        let (bot, server) = mock_bot(vec![
            MockResponse::Disconnect,
            MockResponse::Disconnect,
            MockResponse::Json(SUCCESS_RESPONSE),
        ])
        .await;

        let message = send_message_with_retry(
            bot.send_message(ChatId(1), "hello")
                .reply_parameters(ReplyParameters::new(MessageId(7))),
        )
        .await
        .unwrap();

        assert_eq!(message.id, MessageId(42));
        let requests = server.await.unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests
            .iter()
            .all(|request| request_body(request) == request_body(&requests[0])));
        assert!(request_body(&requests[0]).contains(r#""reply_parameters":{"message_id":7}"#));
    }

    #[tokio::test(start_paused = true)]
    async fn stops_after_four_network_failures() {
        let (bot, server) = mock_bot(vec![MockResponse::Disconnect; 4]).await;

        let error = send_message_with_retry(bot.send_message(ChatId(1), "hello"))
            .await
            .unwrap_err();

        assert!(matches!(error, RequestError::Network(_)));
        let requests = server.await.unwrap();
        assert_eq!(requests.len(), 4);
        assert!(requests
            .iter()
            .all(|request| request_body(request) == request_body(&requests[0])));
    }

    #[tokio::test(start_paused = true)]
    async fn does_not_retry_telegram_api_errors() {
        let (bot, server) = mock_bot(vec![MockResponse::Json(API_ERROR_RESPONSE)]).await;

        let error = send_message_with_retry(bot.send_message(ChatId(1), "hello"))
            .await
            .unwrap_err();

        assert!(matches!(error, RequestError::Api(ApiError::ChatNotFound)));
        assert_eq!(server.await.unwrap().len(), 1);
    }
}
