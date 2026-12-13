use std::collections::BTreeMap;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use deadlock_data::{Error, Result, trace_operation};
use serde_json::Value;

use ureq::http::Uri;

const MAXIMUM_RESPONSE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug)]
struct RequestSchedule {
    minimum_interval: Duration,
    next_request: Instant,
}

#[derive(Clone, Debug)]
pub struct JsonHttpClient {
    base_url: String,
    agent: ureq::Agent,
    timeout: Duration,
    budget: Duration,
    response_limit: u64,
    maximum_attempts: u32,
    schedule: Arc<Mutex<RequestSchedule>>,
}

#[derive(Debug)]
enum RequestOutcome {
    Complete(Value),
    Retry {
        error: Error,
        delay: Duration,
        rate_limited: bool,
    },
    Failed(Error),
}

impl JsonHttpClient {
    /// # Errors
    /// Returns an error if the URL, timeout, or attempt count is invalid.
    pub fn new(base_url: &str, timeout: Duration, maximum_attempts: u32) -> Result<Self> {
        let uri: Uri = base_url
            .parse()
            .map_err(|error| Error::new(format!("Invalid base URL: {error}")))?;
        let loopback = matches!(uri.host(), Some("127.0.0.1" | "[::1]"));
        if !(uri.scheme_str() == Some("https") || loopback && uri.scheme_str() == Some("http"))
            || uri.host().is_none_or(str::is_empty)
            || uri.query().is_some()
            || uri
                .authority()
                .is_some_and(|value| value.as_str().contains('@'))
        {
            return Err(Error::new(
                "Use HTTPS or a loopback URL. Remove credentials and query parameters",
            ));
        }
        if timeout.is_zero() || maximum_attempts == 0 {
            return Err(Error::new("Timeout and maximum attempts must be positive"));
        }
        let configuration = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            agent: configuration.into(),
            response_limit: MAXIMUM_RESPONSE_BYTES,
            timeout,
            budget: timeout
                .checked_mul(maximum_attempts)
                .ok_or_else(|| Error::new("Request deadline exceeds the clock range"))?,
            maximum_attempts,
            schedule: Arc::new(Mutex::new(RequestSchedule {
                minimum_interval: Duration::ZERO,
                next_request: Instant::now(),
            })),
        })
    }

    /// # Errors
    /// Returns an error if a previous request interrupted the shared schedule.
    pub fn set_request_interval(&self, minimum_interval: Duration) -> Result<()> {
        self.schedule
            .lock()
            .map_err(|_| Error::new("Request schedule lock failed"))?
            .minimum_interval = minimum_interval;
        Ok(())
    }

    /// # Errors
    /// Returns an error if the parameters, response, or request schedule is invalid.
    pub fn get_json(&self, path: &str, parameters: &BTreeMap<String, Value>) -> Result<Value> {
        trace_operation("input.http.get_json", None, || {
            self.request_json(path, parameters)
        })
    }

    fn request_json(&self, path: &str, parameters: &BTreeMap<String, Value>) -> Result<Value> {
        let deadline = Instant::now()
            .checked_add(self.budget)
            .ok_or_else(|| Error::new("Request deadline exceeds the clock range"))?;
        let url = format!("{}/{}", self.base_url, path.trim_start_matches('/'));
        let parameters = encode_query_parameters(parameters)?;
        for attempt in 0..self.maximum_attempts {
            self.wait_for_request_slot(deadline)?;
            let remaining = remaining_time(deadline, Duration::ZERO)?;
            match self.send_request(&url, &parameters, attempt, self.timeout.min(remaining)) {
                RequestOutcome::Complete(response) => return Ok(response),
                RequestOutcome::Failed(error) => return Err(error.context("JSON GET failed")),
                RequestOutcome::Retry {
                    error,
                    delay,
                    rate_limited,
                } => {
                    remaining_time(deadline, delay)?;
                    if rate_limited {
                        self.postpone_requests(delay)?;
                    }
                    if attempt + 1 == self.maximum_attempts {
                        return Err(error.context("JSON GET failed after retries"));
                    }
                    std::thread::sleep(delay);
                }
            }
        }
        Err(Error::new("JSON GET has no permitted attempts"))
    }

    fn wait_for_request_slot(&self, deadline: Instant) -> Result<()> {
        loop {
            let delay = {
                let mut schedule = self
                    .schedule
                    .lock()
                    .map_err(|_| Error::new("Request schedule lock failed"))?;
                let now = Instant::now();
                if now >= schedule.next_request {
                    schedule.next_request = now
                        .checked_add(schedule.minimum_interval)
                        .ok_or_else(|| Error::new("Request interval exceeds the clock range"))?;
                    return Ok(());
                }
                schedule.next_request.duration_since(now)
            };
            remaining_time(deadline, delay)?;
            std::thread::sleep(delay);
        }
    }

    fn postpone_requests(&self, delay: Duration) -> Result<()> {
        let mut schedule = self
            .schedule
            .lock()
            .map_err(|_| Error::new("Request schedule lock failed"))?;
        let earliest = Instant::now()
            .checked_add(delay)
            .ok_or_else(|| Error::new("Retry delay exceeds the clock range"))?;
        schedule.next_request = schedule.next_request.max(earliest);
        drop(schedule);
        Ok(())
    }

    fn send_request(
        &self,
        url: &str,
        parameters: &[(String, String)],
        attempt: u32,
        timeout: Duration,
    ) -> RequestOutcome {
        let response = self
            .agent
            .get(url)
            .config()
            .timeout_global(Some(timeout))
            .build()
            .query_pairs(
                parameters
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str())),
            )
            .header("Accept", "application/json")
            .header(
                "User-Agent",
                concat!("deadlock-build-sync/", env!("CARGO_PKG_VERSION")),
            )
            .call();
        let mut response = match response {
            Ok(response) => response,
            Err(error) => return classify_transport_error(&error, attempt),
        };
        let status = response.status();
        if !status.is_success() {
            let error = Error::new(format!("HTTP status {}", status.as_u16()));
            if status.as_u16() == 429 {
                let delay = response
                    .headers()
                    .get("retry-after")
                    .and_then(|value| value.to_str().ok())
                    .and_then(parse_retry_after)
                    .unwrap_or_else(|| calculate_retry_delay(attempt));
                return RequestOutcome::Retry {
                    error,
                    delay,
                    rate_limited: true,
                };
            }
            return if matches!(status.as_u16(), 408 | 500 | 502 | 503 | 504) {
                build_retry_outcome(error, attempt)
            } else {
                RequestOutcome::Failed(error)
            };
        }
        let reader = response
            .body_mut()
            .with_config()
            .limit(self.response_limit)
            .reader();
        let content = match read_decoded(reader, self.response_limit) {
            Ok(bytes) => bytes,
            Err(error) => return classify_transport_error(&ureq::Error::Io(error), attempt),
        };
        match serde_json::from_slice(&content) {
            Ok(data) => RequestOutcome::Complete(data),
            Err(error) => RequestOutcome::Failed(Error::from(error)),
        }
    }
}

fn remaining_time(deadline: Instant, delay: Duration) -> Result<Duration> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if delay >= remaining {
        return Err(Error::new(
            "The request deadline prevents another attempt. Retry later",
        ));
    }
    Ok(remaining)
}

fn read_decoded(reader: impl Read, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Decoded response exceeds the size limit",
        ));
    }
    Ok(bytes)
}

fn encode_query_parameters(parameters: &BTreeMap<String, Value>) -> Result<Vec<(String, String)>> {
    let mut pairs = Vec::new();
    for (key, value) in parameters {
        if let Value::Array(values) = value {
            for value in values {
                pairs.push((key.clone(), encode_query_scalar(key, value)?));
            }
        } else {
            pairs.push((key.clone(), encode_query_scalar(key, value)?));
        }
    }
    Ok(pairs)
}

fn encode_query_scalar(key: &str, value: &Value) -> Result<String> {
    match value {
        Value::Null => Ok(String::new()),
        Value::String(value) => Ok(value.clone()),
        Value::Bool(value) => Ok(value.to_string()),
        Value::Number(value) => Ok(value.to_string()),
        Value::Array(_) | Value::Object(_) => {
            Err(Error::new(format!("Invalid query value: {key}")))
        }
    }
}

fn build_retry_outcome(error: Error, attempt: u32) -> RequestOutcome {
    RequestOutcome::Retry {
        error,
        delay: calculate_retry_delay(attempt),
        rate_limited: false,
    }
}

fn classify_transport_error(error: &ureq::Error, attempt: u32) -> RequestOutcome {
    let transient = match error {
        ureq::Error::Io(io) => matches!(
            io.kind(),
            std::io::ErrorKind::Interrupted
                | std::io::ErrorKind::TimedOut
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::ConnectionAborted
                | std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::UnexpectedEof
        ),
        ureq::Error::Timeout(_) | ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => true,
        _ => false,
    };
    let error = Error::new(error.to_string());
    if transient {
        build_retry_outcome(error, attempt)
    } else {
        RequestOutcome::Failed(error)
    }
}

fn parse_retry_after(value: &str) -> Option<Duration> {
    if let Ok(seconds) = value.trim().parse::<f64>() {
        return Duration::try_from_secs_f64(seconds).ok();
    }
    let deadline = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    let wait = deadline.signed_duration_since(chrono::Utc::now());
    Some(wait.to_std().unwrap_or_default())
}

fn calculate_retry_delay(attempt: u32) -> Duration {
    let jitter = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos()
        % 250_000_000;
    Duration::from_secs(1_u64.checked_shl(attempt).unwrap_or(u64::MAX).min(30))
        + Duration::from_nanos(u64::from(jitter))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn serve_response(headers: &str, body: &[u8]) -> Result<String> {
        use std::io::{BufRead, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}", listener.local_addr()?);
        let response = format!(
            "HTTP/1.1 {headers}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let bytes = body.to_vec();
        std::thread::spawn(move || -> std::io::Result<()> {
            let (mut stream, _) = listener.accept()?;
            stream.set_read_timeout(Some(Duration::from_secs(2)))?;
            let mut reader = std::io::BufReader::new(&stream);
            let mut request = String::new();
            while reader.read_line(&mut request)? != 0 && !request.ends_with("\r\n\r\n") {}
            stream.write_all(response.as_bytes())?;
            stream.write_all(&bytes)
        });
        Ok(url)
    }

    #[test]
    fn reject_gzip_expansion_and_redirects() -> Result<()> {
        // A gzip stream with a JSON string of 1024 letters.
        let compressed = &[
            31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 83, 74, 28, 5, 163, 96, 20, 140, 88, 160, 4, 0, 101,
            202, 47, 253, 2, 4, 0, 0,
        ];
        let url = serve_response("200 OK\r\nContent-Encoding: gzip", compressed)?;
        let mut client = JsonHttpClient::new(&url, Duration::from_secs(2), 1)?;
        client.response_limit = 64;
        let error = client
            .get_json("/", &BTreeMap::new())
            .err()
            .ok_or_else(|| Error::new("Accepted excessive response"))?;
        assert!(error.to_string().contains("Decoded response"));
        let url = serve_response("302 Found\r\nLocation: http://127.0.0.1:1/other", b"")?;
        let client = JsonHttpClient::new(&url, Duration::from_secs(2), 1)?;
        let error = client
            .get_json("/", &BTreeMap::new())
            .err()
            .ok_or_else(|| Error::new("Accepted redirect"))?;
        assert!(error.to_string().contains("302"));
        Ok(())
    }

    #[test]
    fn reject_excessive_retry_delays() -> Result<()> {
        let url = serve_response("429 Too Many Requests\r\nRetry-After: 86400", b"")?;
        let client = JsonHttpClient::new(&url, Duration::from_secs(2), 3)?;
        let error = client
            .get_json("/", &BTreeMap::new())
            .err()
            .ok_or_else(|| Error::new("Accepted rate limit"))?;
        assert!(error.to_string().contains("Retry later"));
        assert!(
            client
                .wait_for_request_slot(Instant::now() + Duration::from_millis(100))
                .is_ok()
        );
        Ok(())
    }

    #[test]
    fn limit_decoded_bytes_and_delays() -> Result<()> {
        assert!(read_decoded(&b"12345"[..], 4).is_err());
        assert_eq!(read_decoded(&b"1234"[..], 4)?, b"1234");
        for value in ["86400", "Thu, 01 Jan 2099 00:00:00 GMT"] {
            let delay =
                parse_retry_after(value).ok_or_else(|| Error::new("Missing retry delay"))?;
            assert!(remaining_time(Instant::now() + Duration::from_secs(180), delay).is_err());
        }
        assert!(JsonHttpClient::new("http://example.org", Duration::from_secs(1), 1).is_err());
        Ok(())
    }
}
