use crate::store::Store;
use anyhow::{bail, Result};
use reqwest::blocking::{Client, Response};
use reqwest::header::{
    HeaderMap, HeaderValue, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED,
};
use serde_json::Value;
use std::{io::Read, sync::Arc, time::Duration};
pub type Progress = Arc<dyn Fn(&str, usize, usize) + Send + Sync>;
#[derive(Clone)]
pub struct Context {
    pub store: Store,
    pub client: Client,
    pub full: bool,
    pub progress: Progress,
}
impl Context {
    pub fn new(store: Store, full: bool, progress: Progress) -> Result<Self> {
        Ok(Self {
            store,
            full,
            progress,
            client: Client::builder()
                .user_agent("QuiverScout-Rust/0.2 (catalog maintainer)")
                .timeout(Duration::from_secs(60))
                .redirect(reqwest::redirect::Policy::limited(5))
                .build()?,
        })
    }
    pub fn say(&self, text: &str, done: usize, total: usize) {
        (self.progress)(text, done, total)
    }
    pub fn request(&self, url: &str, headers: HeaderMap, retries: usize) -> Result<Response> {
        let mut last = None;
        for n in 0..retries.max(1) {
            match self.client.get(url).headers(headers.clone()).send() {
                Ok(r) if r.status().as_u16() != 429 && !r.status().is_server_error() => {
                    return Ok(r)
                }
                Ok(r) => last = Some(format!("HTTP {}", r.status().as_u16())),
                Err(e) => last = Some(e.without_url().to_string()),
            }
            if n + 1 < retries {
                std::thread::sleep(Duration::from_millis(1500 * (n as u64 + 1)))
            }
        }
        bail!("{url}: {}", last.unwrap_or_default())
    }
    fn body(r: Response) -> Result<Vec<u8>> {
        let mut b = Vec::new();
        r.take(128 * 1024 * 1024 + 1).read_to_end(&mut b)?;
        if b.len() > 128 * 1024 * 1024 {
            bail!("HTTP response exceeds size limit")
        }
        Ok(b)
    }
    pub fn fetch(&self, url: &str, cache: bool) -> Result<Vec<u8>> {
        let saved = if cache && !self.full {
            self.store.http(url)?
        } else {
            None
        };
        let mut h = HeaderMap::new();
        if let Some((e, m, _)) = &saved {
            if !e.is_empty() {
                h.insert(IF_NONE_MATCH, HeaderValue::from_str(e)?);
            }
            if !m.is_empty() {
                h.insert(IF_MODIFIED_SINCE, HeaderValue::from_str(m)?);
            }
        }
        let r = self.request(url, h, 3)?;
        if r.status().as_u16() == 304 {
            if let Some((_, _, b)) = saved {
                return Ok(b);
            }
        }
        if !r.status().is_success() {
            bail!("{url}: HTTP {}", r.status().as_u16())
        }
        let etag = r
            .headers()
            .get(ETAG)
            .and_then(|h| h.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let modified = r
            .headers()
            .get(LAST_MODIFIED)
            .and_then(|h| h.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let b = Self::body(r)?;
        if cache && (!etag.is_empty() || !modified.is_empty()) {
            self.store.save_http(url, &etag, &modified, &b)?
        }
        Ok(b)
    }
    pub fn json(&self, url: &str, cache: bool) -> Result<Value> {
        Ok(serde_json::from_slice(&self.fetch(url, cache)?)?)
    }
    pub fn text(&self, url: &str, cache: bool) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.fetch(url, cache)?).into_owned())
    }
    pub fn json_response(r: Response) -> Result<Value> {
        Ok(serde_json::from_slice(&Self::body(r)?)?)
    }
}
pub fn encode(v: &str) -> String {
    url::form_urlencoded::byte_serialize(v.as_bytes()).collect()
}
