// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::response::Error;
use http_body_util::{BodyExt, Limited};
use hyper::{
    Method, Request, Version,
    body::{Body, Incoming},
    header::{
        ACCEPT_ENCODING, AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, COOKIE, HOST, ORIGIN,
        TRANSFER_ENCODING,
    },
};
use std::time::Duration;
use tokio::time::timeout;

pub(super) struct Input {
    pub method: Method,
    pub path: String,
    pub query: Option<String>,
    pub accepts_gzip: bool,
    pub authorization: Option<String>,
    pub body: Vec<u8>,
    pub target_origin: String,
    pub origin_present: bool,
    pub cookie: Option<String>,
    pub csrf: Option<String>,
}
const MAX_BODY: usize = 64 * 1024;

pub(super) async fn read(request: Request<Incoming>) -> Result<Input, Error> {
    let (parts, body) = request.into_parts();
    if parts.version != Version::HTTP_11
        || parts.uri.scheme().is_some()
        || parts.uri.authority().is_some()
    {
        return Err(Error::BadRequest);
    }
    let target_origin = validate_headers(&parts.headers)?;
    let max_body = if parts.uri.path() == super::content::MUTATION_PATH {
        2 * 1024 * 1024
    } else {
        MAX_BODY
    };
    if body.size_hint().lower()
        > u64::try_from(max_body).map_err(|_invalid_limit| Error::Unavailable)?
    {
        return Err(Error::TooLarge);
    }
    let authorization = single(&parts.headers, AUTHORIZATION)?.map(str::to_string);
    if parts.method == Method::POST {
        let content_type = single(&parts.headers, CONTENT_TYPE)?.ok_or(Error::Media)?;
        if !content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .eq_ignore_ascii_case("application/json")
        {
            return Err(Error::Media);
        }
    }
    let collected = timeout(
        Duration::from_secs(10),
        Limited::new(body, max_body).collect(),
    )
    .await
    .map_err(|_timeout| Error::Timeout)?
    .map_err(|error| {
        if error.is::<http_body_util::LengthLimitError>() {
            Error::TooLarge
        } else {
            Error::BadRequest
        }
    })?;
    if collected.trailers().is_some() {
        return Err(Error::BadRequest);
    }
    let bytes = collected.to_bytes();
    if parts.method == Method::GET && !bytes.is_empty() {
        return Err(Error::BadRequest);
    }
    Ok(Input {
        method: parts.method,
        path: parts.uri.path().to_string(),
        query: parts.uri.query().map(str::to_string),
        accepts_gzip: matches!(parts.uri.path(), "/admin/app.js" | "/admin/app.css")
            && accepts_gzip(&parts.headers),
        authorization,
        body: bytes.to_vec(),
        target_origin,
        origin_present: parts.headers.contains_key(ORIGIN),
        cookie: single(&parts.headers, COOKIE)?.map(str::to_string),
        csrf: single(
            &parts.headers,
            hyper::header::HeaderName::from_static("x-ccp-csrf"),
        )?
        .map(str::to_string),
    })
}

// Keep the plain representation on malformed or conflicting preferences.
fn accepts_gzip(headers: &hyper::HeaderMap) -> bool {
    let mut gzip = None;
    let mut wildcard = None;
    let mut identity = None;
    for value in headers.get_all(ACCEPT_ENCODING) {
        let Ok(value) = value.to_str() else {
            return false;
        };
        for item in value.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let Some((coding, weight)) = weighted_coding(item) else {
                return false;
            };
            let preference = if coding.eq_ignore_ascii_case("gzip") {
                &mut gzip
            } else if coding == "*" {
                &mut wildcard
            } else if coding.eq_ignore_ascii_case("identity") {
                &mut identity
            } else {
                continue;
            };
            if preference.replace(weight).is_some() {
                return false;
            }
        }
    }
    let weight = gzip.or(wildcard).unwrap_or(0);
    weight > 0 && weight >= identity.unwrap_or(0)
}

// HTTP qvalues range from 0 to 1 with at most three fractional digits.
fn weighted_coding(item: &str) -> Option<(&str, u16)> {
    let mut parts = item.split(';');
    let coding = parts.next()?.trim();
    if coding.is_empty()
        || !coding
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
    {
        return None;
    }
    let Some(parameter) = parts.next() else {
        return Some((coding, 1000));
    };
    let (name, value) = parameter.trim().split_once('=')?;
    if parts.next().is_some() || !name.eq_ignore_ascii_case("q") {
        return None;
    }
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if fraction.len() > 3 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let thousandths: u16 = fraction
        .bytes()
        .zip([100, 10, 1])
        .map(|(digit, scale)| u16::from(digit - b'0') * scale)
        .sum();
    match whole {
        "0" => Some((coding, thousandths)),
        "1" if thousandths == 0 => Some((coding, 1000)),
        _ => None,
    }
}

pub(super) fn validate_headers(headers: &hyper::HeaderMap) -> Result<String, Error> {
    let host = single(headers, HOST)?.ok_or(Error::BadRequest)?;
    let target =
        url::Url::parse(&format!("https://{host}")).map_err(|_invalid_host| Error::BadRequest)?;
    if !host.is_ascii()
        || host.contains('@')
        || target.host_str().is_none()
        || target.path() != "/"
        || target.query().is_some()
        || target.fragment().is_some()
    {
        return Err(Error::BadRequest);
    }
    if let Some(origin) = single(headers, ORIGIN)? {
        let origin = url::Url::parse(origin).map_err(|_invalid_origin| Error::Forbidden)?;
        if origin.scheme() != "https"
            || origin.origin() != target.origin()
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || !origin.username().is_empty()
            || origin.password().is_some()
        {
            return Err(Error::Forbidden);
        }
    }
    if let Some(encoding) = single(headers, TRANSFER_ENCODING)?
        && !encoding.eq_ignore_ascii_case("chunked")
    {
        return Err(Error::Encoding);
    }
    if let Some(encoding) = single(headers, CONTENT_ENCODING)?
        && !encoding.eq_ignore_ascii_case("identity")
    {
        return Err(Error::Media);
    }
    Ok(target.origin().ascii_serialization())
}

pub(super) fn single(
    headers: &hyper::HeaderMap,
    name: hyper::header::HeaderName,
) -> Result<Option<&str>, Error> {
    let mut values = headers.get_all(name).iter();
    let value = values
        .next()
        .map(|value| value.to_str().map_err(|_invalid_header| Error::BadRequest))
        .transpose()?;
    if values.next().is_some() {
        return Err(Error::BadRequest);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper::header::HeaderValue;

    #[test]
    fn gzip_requires_a_valid_positive_preference() {
        let mut headers = hyper::HeaderMap::new();
        assert!(!accepts_gzip(&headers));
        for value in [
            "gzip",
            "br, GZip ; Q=0.001",
            "gzip;q=1.000, *;q=0",
            "identity;q=0.1, gzip;q=0.2",
            "br, *;q=0.5",
        ] {
            headers.insert(ACCEPT_ENCODING, HeaderValue::from_static(value));
            assert!(accepts_gzip(&headers), "{value}");
        }
        for value in [
            "",
            "br, deflate",
            "xgzip",
            "*;q=0",
            "gzip;q=0, *",
            "gzip;q=0.000",
            "gzip;q=0.1, identity",
            "gzip;q=0.5;q=1",
            "gzip;level=9",
            "gzip;q=",
            "gzip;q=.5",
            "gzip;q=+1",
            "gzip;q=1.001",
            "gzip;q=2",
            "gzip;q=0.0001",
            "gzip;q=1e0",
            "gzip;q=NaN, *",
            "gzip, br;q=bad",
            "gzip, gzip;q=0",
        ] {
            headers.insert(ACCEPT_ENCODING, HeaderValue::from_static(value));
            assert!(!accepts_gzip(&headers), "{value}");
        }
    }

    #[test]
    fn explicit_gzip_exclusion_overrides_wildcard_across_fields() {
        let mut headers = hyper::HeaderMap::new();
        headers.append(ACCEPT_ENCODING, HeaderValue::from_static("*"));
        headers.append(ACCEPT_ENCODING, HeaderValue::from_static("gzip;q=0"));
        assert!(!accepts_gzip(&headers));
    }
}
