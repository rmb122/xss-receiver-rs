use std::{borrow::Cow, collections::HashMap, net::SocketAddr};

use anyhow::anyhow;
use axum::{
    body::Body,
    http::{HeaderMap, Request, header},
};
use encoding_rs::Encoding;
use futures::TryStreamExt;
use multer::Multipart;
use serde_json::Value;
use tokio::io::AsyncReadExt;
use tokio_util::io::{ReaderStream, StreamReader};

use super::multimap::MultiMap;

pub type KeyValues = MultiMap<String, String>;
pub type UploadFile = MultiMap<String, (String, Vec<u8>)>;
pub type PersistedUploadFile = MultiMap<String, (String, String)>;

/// Normalize header names using ASCII case folding, e.g. `cONTENT-tYPE` -> `Content-Type`.
pub fn normalize_header_name(name: &str) -> String {
    let mut uppercase = true;
    name.chars()
        .map(|c| {
            let normalized = if uppercase {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
            uppercase = c == '-';
            normalized
        })
        .collect()
}

fn public_headers(headers: &HeaderMap) -> KeyValues {
    let session_name = header::AUTHORIZATION;
    let mut result = KeyValues::new();
    for (name, raw) in headers {
        let mut value = String::from_utf8_lossy(raw.as_bytes());
        // The root-scoped login cookie must never reach route scripts or request logs.
        if name == header::COOKIE && value.contains(session_name.as_str()) {
            let remaining = value
                .split(';')
                .map(str::trim)
                .filter(|cookie| {
                    cookie
                        .split_once('=')
                        .is_none_or(|(key, _)| key.trim_end() != session_name.as_str())
                })
                .collect::<Vec<_>>()
                .join("; ");
            if remaining.is_empty() {
                continue;
            }
            value = Cow::Owned(remaining);
        }
        result.insert(normalize_header_name(name.as_str()), value.into_owned());
    }
    result
}

#[derive(Debug)]
pub enum ParsedRequestBody {
    None,
    Failed,                      // 解析失败
    Form(KeyValues, UploadFile), // (普通的 post form, file)
    Json(Value),
}

#[derive(Debug)]
pub struct ParsedRequest {
    pub client_addr: SocketAddr,
    pub method: String,
    pub path: String,
    pub raw_query: String,
    pub headers: KeyValues,
    pub parsed_query: KeyValues,

    pub raw_body: Vec<u8>,
    pub parsed_body: ParsedRequestBody,
}

impl ParsedRequest {
    pub async fn new(
        client_addr: SocketAddr,
        request: Request<Body>,
        max_body_size: i64,
    ) -> anyhow::Result<Self> {
        let mut parsed_request = ParsedRequest {
            client_addr,
            method: request.method().to_string(),
            path: request.uri().path().to_string(),
            raw_query: request
                .uri()
                .query()
                .map(|query| format!("?{}", query))
                .unwrap_or_default(),
            parsed_query: {
                let mut parsed_query = KeyValues::new();
                let query = request.uri().query();
                if let Some(query) = query {
                    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
                        parsed_query.insert(key.to_string(), value.to_string());
                    }
                }
                parsed_query
            },
            headers: public_headers(request.headers()),
            raw_body: Vec::new(),
            parsed_body: ParsedRequestBody::None,
        };

        let mut reader = StreamReader::new(
            TryStreamExt::map_err(request.into_body().into_data_stream(), |err| {
                std::io::Error::other(err)
            })
            .into_stream(),
        );

        if max_body_size >= 0 {
            reader
                .take(max_body_size as u64)
                .read_to_end(&mut parsed_request.raw_body)
                .await?;
        } else {
            reader.read_to_end(&mut parsed_request.raw_body).await?;
        }

        // 解析失败, 设置为 Failed
        parsed_request.parsed_body = parsed_request
            .parse_body()
            .await
            .unwrap_or(ParsedRequestBody::Failed);

        Ok(parsed_request)
    }

    fn parse_content_type(content_type: &str) -> (String, HashMap<String, String>) {
        let parsed_content_type;
        let mut attrs = HashMap::new();

        let parts: Vec<&str> = content_type.split(";").map(|x| x.trim()).collect();
        parsed_content_type = parts[0].to_owned().to_lowercase();

        for part in parts.iter().skip(1) {
            if part.len() == 0 {
                continue;
            }

            if let Some((left, mut right)) = part.split_once("=") {
                if right.len() >= 2
                    && ((right.starts_with("'") && right.ends_with("'"))
                        || (right.starts_with('"') && right.ends_with('"')))
                {
                    right = &right[1..right.len() - 1];
                }

                attrs.insert((*left).to_owned().to_ascii_lowercase(), (*right).to_owned());
            } else {
                attrs.insert((*part).to_owned().to_ascii_lowercase(), String::new());
            }
        }

        (parsed_content_type, attrs)
    }

    fn try_decode<T: AsRef<str>>(content: &'_ [u8], charset: Option<T>) -> Cow<'_, [u8]> {
        let charset = match charset {
            None => return Cow::Borrowed(content),
            Some(charset) => charset,
        };

        if let Some(encoding) =
            Encoding::for_label(charset.as_ref().to_ascii_lowercase().as_bytes())
        {
            return Cow::Owned(String::from(encoding.decode_with_bom_removal(content).0).into());
        } else {
            return Cow::Borrowed(content);
        }
    }

    async fn parse_body(&mut self) -> Result<ParsedRequestBody, anyhow::Error> {
        if self.raw_body.len() == 0 {
            // 如果没有请求体, 直接返回
            return Ok(ParsedRequestBody::None);
        }

        let content_type = self
            .headers
            .get(&"Content-Type".to_owned())
            .ok_or(anyhow!("content-type not found in request"))?;

        let (content_type, attrs) = Self::parse_content_type(content_type);

        // try json
        if content_type.ends_with("/json") || content_type.ends_with("+json") {
            let body = Self::try_decode(self.raw_body.as_slice(), attrs.get("charset"));
            return Ok(ParsedRequestBody::Json(serde_json::from_slice::<Value>(
                &body,
            )?));
        }

        // try x-www-form-urlencoded
        if content_type.ends_with("/x-www-form-urlencoded") {
            let body = Self::try_decode(self.raw_body.as_slice(), attrs.get("charset"));

            let mut form = KeyValues::new();
            for (key, value) in form_urlencoded::parse(&body) {
                form.insert(key.to_string(), value.to_string());
            }
            return Ok(ParsedRequestBody::Form(form, UploadFile::new()));
        }

        // try form-data
        if let (true, Some(boundary)) =
            (content_type == "multipart/form-data", attrs.get("boundary"))
        {
            let mut multipart =
                Multipart::new(ReaderStream::new(self.raw_body.as_slice()), boundary);
            let mut form = KeyValues::new();
            let mut file = UploadFile::new();

            while let Ok(Some(mut field)) = multipart.next_field().await {
                let name = if let Some(name) = field.name() {
                    name.to_owned()
                } else {
                    continue;
                };

                let filename = field.file_name().map(|x| x.to_owned());
                let charset = if let Some(content_type) = field.content_type() {
                    content_type
                        .params()
                        .find(|x| x.0.as_str().eq_ignore_ascii_case("charset"))
                        .map(|x| x.1.as_str().to_owned())
                } else {
                    None
                };
                let mut content = Vec::new();

                while let Ok(Some(chunk)) = field.chunk().await {
                    content.extend(chunk);
                }

                match filename {
                    None => {
                        let value = Self::try_decode(&content, charset);
                        form.insert(
                            name.to_string(),
                            String::from(String::from_utf8_lossy(&value)),
                        );
                    }
                    Some(filename) => {
                        file.insert(name.to_string(), (filename, content));
                    }
                }
            }

            return Ok(ParsedRequestBody::Form(form, file));
        }

        return Err(anyhow!("not a valid content-type in request"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_requests_exclude_only_the_login_cookie() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::COOKIE,
            "lang=en; authorization=session; theme=dark"
                .parse()
                .unwrap(),
        );
        headers.append(header::COOKIE, "authorization=another".parse().unwrap());
        let parsed = public_headers(&headers);
        assert_eq!(
            parsed.get_all(&"Cookie".to_owned()).unwrap(),
            &["lang=en; theme=dark"]
        );
    }
}
