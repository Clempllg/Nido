//! `Read` implementation over HTTP `Range` requests.

use std::fmt;
use std::io::{self, Read};

use reqwest::blocking::Client;
use reqwest::header::{
    HeaderValue, ACCEPT_ENCODING, AUTHORIZATION, CONTENT_RANGE, RANGE, USER_AGENT,
};
use reqwest::StatusCode;

/// Size of each lazily fetched chunk.
pub const CHUNK_SIZE: u64 = 2 * 1024 * 1024;
/// Hard cap on the total number of bytes fetched.
pub const MAX_FETCHED: u64 = 32 * 1024 * 1024;

/// A non-success answer to a range request. Its message never contains the URL, which may be a
/// signed CDN link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeHttpStatus(pub u16);

impl fmt::Display for RangeHttpStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HTTP {} for range request", self.0)
    }
}

impl std::error::Error for RangeHttpStatus {}

/// The HTTP status carried by an error raised by [`RangeReader`], if any.
pub fn range_http_status(err: &io::Error) -> Option<u16> {
    err.get_ref()
        .and_then(|e| e.downcast_ref::<RangeHttpStatus>())
        .map(|s| s.0)
}

/// Reads a remote file sequentially, fetching 2 MiB chunks lazily with a 32 MiB hard cap.
///
/// This type performs blocking HTTP: use it from `spawn_blocking`.
pub struct RangeReader {
    client: Client,
    url: String,
    auth: Option<HeaderValue>,
    user_agent: String,
    pos: u64,
    chunk: Vec<u8>,
    chunk_start: u64,
    fetched: u64,
    total: Option<u64>,
}

// Manual Debug so that the authorization header can never be printed.
impl fmt::Debug for RangeReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RangeReader")
            .field("url", &"<redacted>")
            .field("pos", &self.pos)
            .field("fetched", &self.fetched)
            .field("total", &self.total)
            .finish_non_exhaustive()
    }
}

impl RangeReader {
    /// Creates a reader for `url`. `bearer_token`, when given, is sent as `Authorization`
    /// (reqwest drops it on cross-origin redirects) and is never logged or stored.
    pub fn new(
        url: impl Into<String>,
        user_agent: impl Into<String>,
        bearer_token: Option<&str>,
    ) -> io::Result<Self> {
        Self::build(url, user_agent, bearer_token, true)
    }

    /// Like [`RangeReader::new`] for a URL that is already final (a signed CDN link): redirects
    /// are never followed, so no request can leave the origin it was resolved to.
    pub fn new_direct(
        url: impl Into<String>,
        user_agent: impl Into<String>,
        bearer_token: Option<&str>,
    ) -> io::Result<Self> {
        Self::build(url, user_agent, bearer_token, false)
    }

    fn build(
        url: impl Into<String>,
        user_agent: impl Into<String>,
        bearer_token: Option<&str>,
        follow_redirects: bool,
    ) -> io::Result<Self> {
        let auth = match bearer_token {
            Some(t) => {
                let mut v = HeaderValue::from_str(&format!("Bearer {t}"))
                    .map_err(|_| io::Error::other("invalid authorization token"))?;
                v.set_sensitive(true);
                Some(v)
            }
            None => None,
        };
        let mut builder = Client::builder().no_gzip();
        if !follow_redirects {
            builder = builder.redirect(reqwest::redirect::Policy::none());
        }
        let client = builder
            .build()
            .map_err(|e| io::Error::other(e.without_url()))?;
        Ok(Self {
            client,
            url: url.into(),
            auth,
            user_agent: user_agent.into(),
            pos: 0,
            chunk: Vec::new(),
            chunk_start: 0,
            fetched: 0,
            total: None,
        })
    }

    /// Total remote size, known after the first fetch.
    pub fn total_size(&self) -> Option<u64> {
        self.total
    }

    /// Bytes downloaded so far.
    pub fn fetched_bytes(&self) -> u64 {
        self.fetched
    }

    fn fetch(&mut self) -> io::Result<()> {
        if self.fetched >= MAX_FETCHED {
            return Err(io::Error::other(format!(
                "remote read cap of {} MiB exceeded",
                MAX_FETCHED / (1024 * 1024)
            )));
        }
        let want = CHUNK_SIZE.min(MAX_FETCHED - self.fetched);
        let end = self.pos + want - 1;
        let mut req = self
            .client
            .get(&self.url)
            .header(ACCEPT_ENCODING, "identity")
            .header(RANGE, format!("bytes={}-{end}", self.pos))
            .header(USER_AGENT, &self.user_agent);
        if let Some(a) = &self.auth {
            req = req.header(AUTHORIZATION, a.clone());
        }
        let resp = req.send().map_err(|e| io::Error::other(e.without_url()))?;
        match resp.status() {
            StatusCode::PARTIAL_CONTENT => {}
            StatusCode::RANGE_NOT_SATISFIABLE => {
                self.chunk.clear();
                self.chunk_start = self.pos;
                return Ok(());
            }
            StatusCode::OK => {
                return Err(io::Error::other("server ignored the Range header"));
            }
            other => {
                return Err(io::Error::other(RangeHttpStatus(other.as_u16())));
            }
        }
        if let Some(total) = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|t| t.parse::<u64>().ok())
        {
            self.total = Some(total);
        }
        let bytes = resp
            .bytes()
            .map_err(|e| io::Error::other(e.without_url()))?;
        self.fetched += bytes.len() as u64;
        self.chunk = bytes.to_vec();
        self.chunk_start = self.pos;
        Ok(())
    }
}

impl Read for RangeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if let Some(total) = self.total {
            if self.pos >= total {
                return Ok(0);
            }
        }
        let chunk_end = self.chunk_start + self.chunk.len() as u64;
        if self.pos < self.chunk_start || self.pos >= chunk_end {
            self.fetch()?;
            if self.chunk.is_empty() {
                return Ok(0);
            }
        }
        let offset = (self.pos - self.chunk_start) as usize;
        let n = buf.len().min(self.chunk.len() - offset);
        buf[..n].copy_from_slice(&self.chunk[offset..offset + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    use super::*;
    use crate::gguf::test_util::{GgufBuilder, V};
    use crate::gguf::{read_metadata, read_metadata_from_url, GgufError};

    /// Serves `data` honouring `Range: bytes=a-b` and counts requests.
    struct RangeResponder {
        data: Arc<Vec<u8>>,
        hits: Arc<AtomicUsize>,
        ignore_range: bool,
    }

    impl Respond for RangeResponder {
        fn respond(&self, req: &Request) -> ResponseTemplate {
            self.hits.fetch_add(1, Ordering::SeqCst);
            assert_eq!(
                req.headers
                    .get("accept-encoding")
                    .and_then(|v| v.to_str().ok()),
                Some("identity")
            );
            if self.ignore_range {
                return ResponseTemplate::new(200).set_body_bytes(self.data.to_vec());
            }
            let range = req
                .headers
                .get("range")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("bytes="))
                .and_then(|v| v.split_once('-'))
                .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)));
            let Some((start, end)) = range else {
                return ResponseTemplate::new(400);
            };
            let len = self.data.len();
            if start >= len {
                return ResponseTemplate::new(416);
            }
            let end = end.min(len - 1);
            ResponseTemplate::new(206)
                .insert_header("Content-Range", format!("bytes {start}-{end}/{len}"))
                .set_body_bytes(self.data[start..=end].to_vec())
        }
    }

    async fn serve(data: Vec<u8>, ignore_range: bool) -> (MockServer, Arc<AtomicUsize>) {
        let server = MockServer::start().await;
        let hits = Arc::new(AtomicUsize::new(0));
        Mock::given(method("GET"))
            .and(path("/m.gguf"))
            .respond_with(RangeResponder {
                data: Arc::new(data),
                hits: hits.clone(),
                ignore_range,
            })
            .mount(&server)
            .await;
        (server, hits)
    }

    fn model_bytes() -> Vec<u8> {
        GgufBuilder::new(3)
            .kv("general.architecture", V::Str("llama".into()))
            .kv("llama.block_count", V::U32(8))
            .kv("llama.embedding_length", V::U32(256))
            .kv("llama.attention.head_count", V::U32(8))
            .kv("tokenizer.ggml.model", V::Str("x".into()))
            .build()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn reads_metadata_with_a_single_range_request() {
        let (server, hits) = serve(model_bytes(), false).await;
        let url = format!("{}/m.gguf", server.uri());
        let meta = tokio::task::spawn_blocking(move || read_metadata_from_url(&url, "test", None))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(meta.block_count, 8);
        assert_eq!(hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sends_authorization_header_when_token_given() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(header("authorization", "Bearer secret-token"))
            .respond_with(RangeResponder {
                data: Arc::new(model_bytes()),
                hits: Arc::new(AtomicUsize::new(0)),
                ignore_range: false,
            })
            .mount(&server)
            .await;
        let url = format!("{}/m.gguf", server.uri());
        let r = tokio::task::spawn_blocking(move || {
            let mut rr = RangeReader::new(url, "test", Some("secret-token"))?;
            let dbg = format!("{rr:?}");
            assert!(!dbg.contains("secret-token"));
            read_metadata(&mut rr).map_err(|e| io::Error::other(e.to_string()))
        })
        .await
        .unwrap();
        assert!(r.is_ok(), "{r:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn fetches_chunks_lazily_across_chunk_boundaries() {
        let data: Vec<u8> = (0..(CHUNK_SIZE * 2 + 100))
            .map(|i| (i % 251) as u8)
            .collect();
        let expected = data.clone();
        let (server, hits) = serve(data, false).await;
        let url = format!("{}/m.gguf", server.uri());
        let got = tokio::task::spawn_blocking(move || {
            let mut rr = RangeReader::new(url, "test", None).unwrap();
            let mut out = Vec::new();
            rr.read_to_end(&mut out).unwrap();
            (out, rr.total_size())
        })
        .await
        .unwrap();
        assert_eq!(got.0, expected);
        assert_eq!(got.1, Some(expected.len() as u64));
        // 3 data chunks; EOF is detected from Content-Range without a 4th request.
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn enforces_the_32_mib_cap() {
        let data = vec![0u8; (MAX_FETCHED + CHUNK_SIZE) as usize];
        let (server, _) = serve(data, false).await;
        let url = format!("{}/m.gguf", server.uri());
        let (res, fetched) = tokio::task::spawn_blocking(move || {
            let mut rr = RangeReader::new(url, "test", None).unwrap();
            let mut out = Vec::new();
            (rr.read_to_end(&mut out), rr.fetched_bytes())
        })
        .await
        .unwrap();
        assert!(res.is_err());
        assert_eq!(fetched, MAX_FETCHED);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn errors_when_server_ignores_range() {
        let (server, _) = serve(model_bytes(), true).await;
        let url = format!("{}/m.gguf", server.uri());
        let r = tokio::task::spawn_blocking(move || read_metadata_from_url(&url, "test", None))
            .await
            .unwrap();
        assert!(matches!(r, Err(GgufError::Io(_))));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn http_errors_surface_as_io_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let url = format!("{}/nope.gguf", server.uri());
        let r = tokio::task::spawn_blocking(move || read_metadata_from_url(&url, "test", None))
            .await
            .unwrap();
        assert!(matches!(r, Err(GgufError::Io(_))));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn truncated_remote_file_is_reported() {
        let mut data = model_bytes();
        data.truncate(60);
        let (server, _) = serve(data, false).await;
        let url = format!("{}/m.gguf", server.uri());
        let r = tokio::task::spawn_blocking(move || read_metadata_from_url(&url, "test", None))
            .await
            .unwrap();
        assert!(matches!(r, Err(GgufError::Truncated)));
    }
}
