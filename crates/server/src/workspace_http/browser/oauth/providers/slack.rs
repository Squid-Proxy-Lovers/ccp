// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use aws_lc_rs::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};

#[derive(Deserialize)]
struct Header {
    alg: String,
    kid: String,
    crit: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Keys {
    keys: Vec<Jwk>,
}

#[derive(Deserialize)]
struct Jwk {
    kty: String,
    kid: String,
    alg: Option<String>,
    #[serde(rename = "use")]
    usage: Option<String>,
    n: String,
    e: String,
}

#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: String,
    sub: String,
    nonce: String,
    exp: i64,
    iat: i64,
    nbf: Option<i64>,
    azp: Option<String>,
    at_hash: Option<String>,
    #[serde(rename = "https://slack.com/team_id")]
    team: Option<String>,
    #[serde(rename = "https://slack.com/user_id")]
    user: Option<String>,
}

#[derive(Deserialize)]
struct UserInfo {
    ok: bool,
    sub: String,
    #[serde(rename = "https://slack.com/team_id")]
    team: String,
}

pub(super) fn valid_id(value: &str) -> bool {
    (2..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

fn bytes(input: &str) -> Result<Vec<u8>, Error> {
    URL_SAFE_NO_PAD
        .decode(input)
        .map_err(|_encoding| Error::Forbidden)
}

pub(super) async fn verify(
    http: &Http,
    config: &Registration,
    nonce: &str,
    token: &Token,
) -> Result<String, Error> {
    if token.ok != Some(true) {
        return Err(Error::Forbidden);
    }
    let jwt = token.id_token.as_deref().ok_or(Error::Forbidden)?;
    let (signed, signature) = jwt.rsplit_once('.').ok_or(Error::Forbidden)?;
    let (header, payload) = signed.split_once('.').ok_or(Error::Forbidden)?;
    let header: Header = decode(&bytes(header)?)?;
    if header.alg != "RS256" || header.kid.is_empty() || header.crit.is_some() {
        return Err(Error::Forbidden);
    }
    let keys: Keys = http
        .fetch(http.client.get("https://slack.com/openid/connect/keys"))
        .await?;
    let mut matches = keys.keys.into_iter().filter(|k| k.kid == header.kid);
    let key = matches.next().ok_or(Error::Forbidden)?;
    if matches.next().is_some()
        || key.kty != "RSA"
        || key.alg.is_some_and(|a| a != "RS256")
        || key.usage.is_some_and(|u| u != "sig")
    {
        return Err(Error::Forbidden);
    }
    RsaPublicKeyComponents {
        n: bytes(&key.n)?,
        e: bytes(&key.e)?,
    }
    .verify(
        &RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &bytes(signature)?,
    )
    .map_err(|_invalid| Error::Forbidden)?;
    let claims: Claims = decode(&bytes(payload)?)?;
    let subject = claims.check(
        config,
        nonce,
        &token.access_token,
        crate::instance_tls::now().map_err(unavailable)?,
    )?;
    // Only openid is requested. Resolve the current workspace via userInfo
    // even when the optional workspace extension is absent from the JWT.
    let info: UserInfo = http
        .fetch(
            http.client
                .post("https://slack.com/api/openid.connect.userInfo")
                .header("content-type", "application/x-www-form-urlencoded")
                .bearer_auth(&token.access_token),
        )
        .await?;
    if !info.ok || info.sub != subject || info.team != config.tenant {
        return Err(Error::Forbidden);
    }
    Ok(subject)
}

impl Claims {
    fn check(
        self,
        config: &Registration,
        nonce: &str,
        access: &str,
        now: i64,
    ) -> Result<String, Error> {
        if self.iss != "https://slack.com"
            || self.aud != config.client_id
            || self.azp.is_some_and(|id| id != config.client_id)
            || self.nonce != nonce
            || self.exp <= now
            || self.exp <= self.iat
            || self.iat > now + 60
            || self.iat < now - 360
            || self.nbf.is_some_and(|t| t > now)
        {
            return Err(Error::Forbidden);
        }
        if self.team.is_some_and(|team| team != config.tenant)
            || !valid_id(&self.sub)
            || self.user.is_some_and(|user| user != self.sub)
        {
            return Err(Error::Forbidden);
        }
        if let Some(hash) = self.at_hash {
            let digest = Sha256::digest(access);
            if hash != URL_SAFE_NO_PAD.encode(digest.split_at(16).0) {
                return Err(Error::Forbidden);
            }
        }
        Ok(self.sub)
    }
}
