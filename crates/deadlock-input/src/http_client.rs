use std::collections::BTreeMap;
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
        if !matches!(uri.scheme_str(), Some("http" | "https"))
            || uri.host().is_none_or(str::is_empty)
            || uri.query().is_some()
            || uri
                .authority()
                .is_some_and(|value| value.as_str().contains('@'))
        {
            return Err(Error::new(
                "Base URL must be an absolute HTTP(S) URL without credentials or a query",
            ));
        }
        if timeout.is_zero() || maximum_attempts == 0 {
            return Err(Error::new("Timeout and maximum attempts must be positive"));
        }
        let configuration = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build();
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            agent: configuration.into(),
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
        let url = format!("{}/{}", self.base_url, path.trim_start_matches('/'));
        let parameters = encode_query_parameters(parameters)?;
        for attempt in 0..self.maximum_attempts {
            self.wait_for_request_slot()?;
            match self.send_request(&url, &parameters, attempt) {
                RequestOutcome::Complete(response) => return Ok(response),
                RequestOutcome::Failed(error) => return Err(error.context("JSON GET failed")),
                RequestOutcome::Retry {
                    error,
                    delay,
                    rate_limited,
                } => {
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

    fn wait_for_request_slot(&self) -> Result<()> {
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
    ) -> RequestOutcome {
        let response = self
            .agent
            .get(url)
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
        let content = match response
            .body_mut()
            .with_config()
            .limit(MAXIMUM_RESPONSE_BYTES)
            .read_to_vec()
        {
            Ok(content) => content,
            Err(error) => return classify_transport_error(&error, attempt),
        };
        match serde_json::from_slice(&content) {
            Ok(data) => RequestOutcome::Complete(data),
            Err(error) => RequestOutcome::Failed(Error::from(error)),
        }
    }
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
