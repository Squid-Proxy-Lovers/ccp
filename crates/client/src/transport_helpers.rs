// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail};
use protocol::{ClientRequest, ErrorCode, ErrorResponse, ServerResponse, decode, encode};
use reqwest::Url;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, pem::PemObject};
use rustls::{ClientConfig, RootCertStore};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::enrollment_structs::StoredEnrollment;

pub(crate) struct PersistentClientConnection {
    pub(crate) stream: TlsStream<TcpStream>,
}

pub(crate) async fn connect_mtls(
    enrollment: &StoredEnrollment,
) -> anyhow::Result<PersistentClientConnection> {
    check_cert_time(enrollment)?;
    let url =
        Url::parse(&enrollment.metadata.mtls_endpoint).context("invalid mTLS endpoint URL")?;
    let host = url
        .host_str()
        .context("mTLS endpoint missing host")?
        .to_string();
    let port = url
        .port_or_known_default()
        .context("mTLS endpoint missing port")?;
    let address = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };

    let ca_pem = std::fs::read(enrollment.directory.join("ca.pem")).with_context(|| {
        format!(
            "failed to read {}",
            enrollment.directory.join("ca.pem").display()
        )
    })?;
    let client_cert_pem =
        std::fs::read(enrollment.directory.join("client.pem")).with_context(|| {
            format!(
                "failed to read {}",
                enrollment.directory.join("client.pem").display()
            )
        })?;
    let client_key_pem =
        std::fs::read(enrollment.directory.join("client.key")).with_context(|| {
            format!(
                "failed to read {}",
                enrollment.directory.join("client.key").display()
            )
        })?;

    let mut root_store = RootCertStore::empty();
    for cert in CertificateDer::pem_slice_iter(&ca_pem) {
        root_store
            .add(cert.context("failed to parse CA certificate")?)
            .context("failed to add CA certificate to root store")?;
    }

    let cert_chain = CertificateDer::pem_slice_iter(&client_cert_pem)
        .collect::<Result<Vec<_>, _>>()
        .context("failed to parse client certificate chain")?;
    let private_key = PrivateKeyDer::from_pem_slice(&client_key_pem)
        .context("failed to parse client private key")?;

    let provider = rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .context("failed to select client TLS versions")?
        .with_root_certificates(root_store)
        .with_client_auth_cert(cert_chain, private_key)
        .context("failed to build rustls client config")?;
    let connector = TlsConnector::from(Arc::new(config));

    let stream = TcpStream::connect(&address)
        .await
        .with_context(|| format!("failed to connect to {address}"))?;
    stream.set_nodelay(true).ok();
    let server_name = ServerName::try_from(host.clone()).context("invalid TLS server name")?;
    let tls_stream = connector
        .connect(server_name, stream)
        .await
        .context("mTLS handshake failed")?;

    Ok(PersistentClientConnection { stream: tls_stream })
}

fn check_cert_time(enrollment: &StoredEnrollment) -> anyhow::Result<()> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before UNIX_EPOCH")?
        .as_secs();
    if now >= enrollment.metadata.client_cert_expires_at {
        bail!(
            "client certificate expired at unix={}; request a new enrollment token and re-enroll",
            enrollment.metadata.client_cert_expires_at
        );
    }
    Ok(())
}

impl PersistentClientConnection {
    pub(crate) async fn request(
        &mut self,
        request: ClientRequest,
    ) -> anyhow::Result<ServerResponse> {
        write_frame(&mut self.stream, &request).await?;
        read_frame(&mut self.stream)
            .await?
            .context("server closed the TLS session before responding")
    }
}

// Keep the CLI's Value map ordering without first writing and reparsing compact JSON.
pub(crate) fn response_to_json(response: ServerResponse) -> anyhow::Result<Value> {
    match response {
        ServerResponse::EntrySummaries(entries) => {
            serde_json::to_value(entries).context("failed to serialize entry summaries")
        }
        ServerResponse::ShelfSummaries(entries) => {
            serde_json::to_value(entries).context("failed to serialize shelf summaries")
        }
        ServerResponse::BookSummaries(entries) => {
            serde_json::to_value(entries).context("failed to serialize book summaries")
        }
        ServerResponse::SearchContextResults(results) => {
            serde_json::to_value(results).context("failed to serialize context search results")
        }
        ServerResponse::DeletedEntries(entries) => {
            serde_json::to_value(entries).context("failed to serialize deleted entries")
        }
        ServerResponse::Entry(entry)
        | ServerResponse::EntryAdded { entry, .. }
        | ServerResponse::EntryAtTime(entry) => {
            serde_json::to_value(entry).context("failed to serialize message entry")
        }
        ServerResponse::AppendResult(result) => {
            serde_json::to_value(result).context("failed to serialize append result")
        }
        ServerResponse::Deleted(result) => {
            serde_json::to_value(result).context("failed to serialize delete result")
        }
        ServerResponse::Restored(result) => {
            serde_json::to_value(result).context("failed to serialize restore result")
        }
        ServerResponse::History(history) => {
            serde_json::to_value(history).context("failed to serialize history")
        }
        ServerResponse::ExportedBundle(bundle) => {
            serde_json::to_value(bundle).context("failed to serialize bundle")
        }
        ServerResponse::ImportResult(result) => {
            serde_json::to_value(result).context("failed to serialize import result")
        }
        ServerResponse::CertRevoked(result) => {
            serde_json::to_value(result).context("failed to serialize revoke result")
        }
        ServerResponse::Pong => Ok(serde_json::json!({ "status": "ok" })),
        ServerResponse::ShelfAdded(result) => {
            serde_json::to_value(result).context("failed to serialize shelf added result")
        }
        ServerResponse::BookAdded(result) => {
            serde_json::to_value(result).context("failed to serialize book added result")
        }
        ServerResponse::HandshakeOk(info) => {
            serde_json::to_value(info).context("failed to serialize handshake response")
        }
        ServerResponse::ShelfDeleted(result) => {
            serde_json::to_value(result).context("failed to serialize shelf deleted result")
        }
        ServerResponse::Brief(brief) => {
            serde_json::to_value(brief).context("failed to serialize session brief")
        }
        ServerResponse::HandshakeRejected(info) => {
            anyhow::bail!(
                "protocol version mismatch: server={}, client={}",
                info.protocol_version,
                protocol::PROTOCOL_VERSION
            )
        }
        ServerResponse::Error(error) => Err(error_response_to_anyhow(error)),
    }
}

pub(crate) fn error_response_to_anyhow(error: ErrorResponse) -> anyhow::Error {
    let label = match error.code {
        ErrorCode::BadRequest => "bad request",
        ErrorCode::Forbidden => "forbidden",
        ErrorCode::NotFound => "not found",
        ErrorCode::Internal => "internal error",
    };
    anyhow::anyhow!("{label}: {}", error.message)
}

async fn read_frame<T, R>(reader: &mut R) -> anyhow::Result<Option<T>>
where
    T: serde::de::DeserializeOwned,
    R: AsyncRead + Unpin,
{
    let mut header = [0u8; 4];
    match reader.read_exact(&mut header).await {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error).context("failed to read frame header"),
    }

    let frame_len = u32::from_be_bytes(header) as usize;
    if frame_len == 0 {
        bail!("empty frames are not allowed");
    }
    if frame_len > 8 * 1024 * 1024 {
        bail!("frame exceeds maximum size");
    }

    let mut payload = vec![0u8; frame_len];
    reader
        .read_exact(&mut payload)
        .await
        .context("failed to read frame payload")?;
    decode(&payload).context("failed to decode frame").map(Some)
}

async fn write_frame<T, W>(writer: &mut W, value: &T) -> anyhow::Result<()>
where
    T: serde::Serialize,
    W: AsyncWrite + Unpin,
{
    let payload = encode(value).context("failed to encode frame")?;
    let frame_len = u32::try_from(payload.len()).context("encoded frame is too large")?;
    writer
        .write_all(&frame_len.to_be_bytes())
        .await
        .context("failed to write frame header")?;
    writer
        .write_all(&payload)
        .await
        .context("failed to write frame payload")?;
    writer.flush().await.context("failed to flush frame")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::{DuplicateWarning, MessageEntry, MessageHistoryEntry, ServerVersionInfo};

    fn assert_pretty_response(response: ServerResponse, payload: &impl serde::Serialize) {
        // Compare bytes with the former CLI path, including key order and escaping.
        let compact = serde_json::to_string(payload).unwrap();
        let parsed: Value = serde_json::from_str(&compact).unwrap();
        let actual = response_to_json(response).unwrap();
        assert_eq!(
            serde_json::to_string_pretty(&actual).unwrap(),
            serde_json::to_string_pretty(&parsed).unwrap()
        );
    }

    #[test]
    fn entry_responses_print_only_the_entry() {
        let entry = MessageEntry {
            name: "notes".into(),
            description: "test".into(),
            labels: vec!["z".into(), "a".into()],
            context: "line 1\n\"line 2\" \\ 🦑".into(),
            shelf_name: "main".into(),
            book_name: "default".into(),
            shelf_description: String::new(),
            book_description: String::new(),
        };
        assert_pretty_response(ServerResponse::Entry(entry.clone()), &entry);
        assert_pretty_response(ServerResponse::EntryAtTime(entry.clone()), &entry);
        assert_pretty_response(
            ServerResponse::EntryAdded {
                entry: entry.clone(),
                duplicate_warning: Some(DuplicateWarning {
                    existing_name: "other".into(),
                    existing_shelf: "main".into(),
                    existing_book: "default".into(),
                    similarity: "0.9".into(),
                }),
            },
            &entry,
        );
    }

    #[test]
    fn history_preserves_array_and_nullable_fields() {
        let history = vec![MessageHistoryEntry {
            operation_id: "op".into(),
            client_common_name: "test".into(),
            agent_name: None,
            host_name: Some("host".into()),
            reason: None,
            appended_content: "\tdata\r\n".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
        }];
        assert_pretty_response(ServerResponse::History(history.clone()), &history);
    }

    #[test]
    fn pong_and_handshake_keep_their_cli_shapes() {
        assert_pretty_response(ServerResponse::Pong, &serde_json::json!({"status": "ok"}));
        let mut info = ServerVersionInfo {
            protocol_version: protocol::PROTOCOL_VERSION,
            server_version: "1.0".into(),
            schema_version: u32::MAX,
            compatible: true,
        };
        assert_pretty_response(ServerResponse::HandshakeOk(info.clone()), &info);
        info.protocol_version = 0;
        info.compatible = false;
        let error = response_to_json(ServerResponse::HandshakeRejected(info)).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "protocol version mismatch: server=0, client={}",
                protocol::PROTOCOL_VERSION
            )
        );
    }

    #[test]
    fn response_errors_preserve_labels_and_message() {
        for (code, label) in [
            (ErrorCode::BadRequest, "bad request"),
            (ErrorCode::Forbidden, "forbidden"),
            (ErrorCode::NotFound, "not found"),
            (ErrorCode::Internal, "internal error"),
        ] {
            let response = ServerResponse::Error(ErrorResponse {
                code,
                message: "details".into(),
            });
            assert_eq!(
                response_to_json(response).unwrap_err().to_string(),
                format!("{label}: details")
            );
        }
    }
}
