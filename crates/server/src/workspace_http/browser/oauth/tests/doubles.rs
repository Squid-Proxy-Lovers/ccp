// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use aws_lc_rs::{
    rand::SystemRandom,
    rsa::{KeyPair, KeySize},
    signature::{KeyPair as _, RSA_PKCS1_SHA256},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use x509_parser::{prelude::FromDer, public_key::RSAPublicKey};

pub(super) struct Double {
    key: KeyPair,
    pub challenge: Mutex<String>,
    pub fault: Mutex<&'static str>,
}

impl Double {
    pub fn new() -> Self {
        Self {
            key: KeyPair::generate(KeySize::Rsa2048).unwrap(),
            challenge: Mutex::default(),
            fault: Mutex::default(),
        }
    }
    fn jwks(&self) -> Value {
        let (_, public) = RSAPublicKey::from_der(self.key.public_key().as_ref()).unwrap();
        let n = public.modulus.strip_prefix(&[0]).unwrap_or(public.modulus);
        json!({"keys":[{"kty":"RSA","use":"sig","kid":"local","n":B64.encode(n),"e":B64.encode(public.exponent)}]})
    }
    fn signed(&self, fault: &str) -> String {
        let now = crate::instance_tls::now().unwrap();
        let mut claims = json!({"iss":"https://slack.com","aud":"123.456","sub":"U123",
            "https://slack.com/team_id":"T456","https://slack.com/user_id":"U123",
            "iat":now,"exp":now+300,"nonce":*self.challenge.lock().unwrap()});
        match fault {
            "issuer" => claims["iss"] = json!("https://example.invalid"),
            "team" => claims["https://slack.com/team_id"] = json!("T789"),
            "audience" => claims["aud"] = json!("123.999"),
            "nonce" => claims["nonce"] = json!("other"),
            "expired" => claims["exp"] = json!(now - 1),
            "subject" => claims["sub"] = json!("U999"),
            "hash" => claims["at_hash"] = json!("invalid"),
            _ => {}
        }
        let header = json!({"kid":"local","alg":if fault=="algorithm"{"none"}else{"RS256"}});
        let signed = format!(
            "{}.{}",
            B64.encode(header.to_string()),
            B64.encode(claims.to_string())
        );
        let mut signature = vec![0; self.key.public_modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                signed.as_bytes(),
                &mut signature,
            )
            .unwrap();
        if fault == "signature" {
            signature[0] ^= 1;
        }
        format!("{signed}.{}", B64.encode(signature))
    }
    pub fn reply(&self, request: reqwest::Request) -> Result<Vec<u8>, Error> {
        let fault = *self.fault.lock().map_err(unavailable)?;
        if fault == "outage" {
            return Err(Error::Unavailable);
        }
        if fault == "oversized" {
            return Ok(vec![0; 65537]);
        }
        let url = request.url().as_str();
        let response = match url {
            "https://discord.com/api/oauth2/token"
            | "https://slack.com/api/openid.connect.token" => {
                assert_eq!(request.method(), &Method::POST);
                assert!(
                    request.headers()["authorization"]
                        .to_str()
                        .map_err(unavailable)?
                        .starts_with("Basic ")
                );
                let body = request
                    .body()
                    .and_then(reqwest::Body::as_bytes)
                    .ok_or(Error::BadRequest)?;
                let form = url::form_urlencoded::parse(body).collect::<HashMap<_, _>>();
                assert!(form["code"] == "approved" && form["grant_type"] == "authorization_code");
                assert!(!form.contains_key("client_secret"));
                if url.contains("discord.com") {
                    assert!(form["redirect_uri"].ends_with(DISCORD_CALLBACK));
                    assert!(
                        B64.encode(Sha256::digest(form["code_verifier"].as_bytes()))
                            == *self.challenge.lock().map_err(unavailable)?
                    );
                    json!({"token_type":"Bearer","access_token":"local-access","refresh_token":"local-refresh"})
                } else {
                    assert!(form["redirect_uri"].ends_with(SLACK_CALLBACK));
                    json!({"token_type":"Bearer","ok":true,"access_token":"local-access","id_token":self.signed(fault)})
                }
            }
            "https://slack.com/openid/connect/keys" => {
                assert!(!request.headers().contains_key("authorization"));
                self.jwks()
            }
            "https://slack.com/api/openid.connect.userInfo" => {
                assert_eq!(request.method(), &Method::POST);
                assert!(request.headers()["authorization"] == "Bearer local-access");
                json!({"ok":fault!="deactivated","sub":if fault=="different"{"U234"}else{"U123"},
                    "https://slack.com/team_id":if fault=="moved"{"T789"}else{"T456"}})
            }
            "https://discord.com/api/v10/users/@me" => {
                assert!(request.headers()["authorization"] == "Bearer local-access");
                json!({"id":"112233","username":"operator","global_name":"Reef",
                    "avatar":if matches!(fault,"portrait"|"broken") {Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")} else {None}})
            }
            "https://cdn.discordapp.com/avatars/112233/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.png?size=64"
            | "https://cdn.discordapp.com/guilds/9988/users/112233/avatars/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.png?size=64" =>
            {
                assert!(!request.headers().contains_key("authorization"));
                if fault == "broken" {
                    return Err(Error::Unavailable);
                }
                assert!(url.contains("guilds/9988/"));
                return Ok(b"\x89PNG\r\n\x1a\n".to_vec());
            }
            "https://discord.com/api/v10/users/@me/guilds/9988/member" => {
                assert!(request.headers()["authorization"] == "Bearer local-access");
                if fault == "removed" {
                    return Err(Error::Unavailable);
                }
                let roles = match fault {
                    "editor" => vec!["1234567891234567890", "202"],
                    "reviewer" => vec!["202"],
                    "blocked" => vec!["1234567891234567890", "202", "303"],
                    "bad-role" => vec!["202", "nan"],
                    _ => vec![],
                };
                json!({"roles":roles,"user":{"id":"112233"},"pending":fault=="pending",
                    "nick":if fault=="portrait" {Some("Squid")} else {None},
                    "avatar":if fault=="portrait" {Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")} else {None}})
            }
            _ => panic!("unexpected provider request"),
        };
        serde_json::to_vec(&response).map_err(unavailable)
    }
}
