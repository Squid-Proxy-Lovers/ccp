// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later
//! Test the actual command, printed trust anchors and graceful restart, not only
//! its in-process server constructor. No setup secrets are printed by this test.
#[cfg(test)]
#[cfg(unix)]
mod tests {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{path::Path, process::Stdio, time::Duration};
    use tokio::{
        io::{AsyncBufReadExt, BufReader},
        process::{Child, Command},
        time::timeout,
    };
    use uuid::Uuid;

    struct Started {
        child: Child,
        origin: String,
        path: String,
        ca: String,
        leaf: String,
    }
    fn up(directory: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_server"));
        command
            .arg("up")
            .arg("--data-dir")
            .arg(directory)
            .args([
                "--https-listen",
                "127.0.0.1:0",
                "--mtls-listen",
                "127.0.0.1:0",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }
    async fn start(mut command: Command) -> Started {
        let mut child = command.spawn().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut output = Vec::new();
        for _ in 0..4 {
            output.push(
                timeout(Duration::from_secs(10), lines.next_line())
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap(),
            );
        }
        let url = reqwest::Url::parse(output[0].strip_prefix("Open: ").unwrap()).unwrap();
        assert_eq!(url.scheme(), "https");
        assert!(url.fragment().is_none());
        assert!(url.query().is_none());
        assert!(!output.iter().any(|line| line.contains("ccp_setup_")));
        let ca = output[1]
            .strip_prefix("CA SHA-256: ")
            .unwrap()
            .replace(':', "");
        let leaf = output[2]
            .strip_prefix("Server leaf SHA-256: ")
            .unwrap()
            .replace(':', "");
        assert!(output[3].contains("not installed automatically"));
        Started {
            child,
            origin: url.origin().ascii_serialization(),
            path: url.path().to_owned(),
            ca,
            leaf,
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    async fn open_passes_only_the_local_url_and_a_slow_opener_cannot_hold_up_shutdown() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ccp-up-browser-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let fake = dir.join(program);
        let recorded = dir.join("arguments");
        std::fs::write(
            &fake,
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$CCP_TEST_RECORD\"\nexec /bin/sleep 60\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();

        let data = dir.join("instance");
        let mut command = up(&data);
        // The server process can only find the fake helper, never the desktop opener.
        command
            .arg("--open")
            .env("PATH", &dir)
            .env("CCP_TEST_RECORD", &recorded)
            .env("DISPLAY", ":1")
            .env_remove("SSH_CLIENT")
            .env_remove("SSH_CONNECTION")
            .env_remove("SSH_TTY");
        let started = start(command).await;
        let url = format!("{}/admin/setup", started.origin);
        timeout(Duration::from_secs(5), async {
            while std::fs::read_to_string(&recorded)
                .unwrap_or_default()
                .is_empty()
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(recorded).unwrap(),
            format!("{url}\n")
        );
        let response = client(&data, &started).get(&url).send().await.unwrap();
        assert_eq!(response.status(), 200);
        stop(started).await;
        std::fs::remove_dir_all(dir).unwrap();
    }
    async fn stop(mut started: Started) {
        let id = started.child.id().unwrap().to_string();
        assert!(
            Command::new("/bin/kill")
                .args(["-INT", &id])
                .status()
                .await
                .unwrap()
                .success()
        );
        assert!(
            timeout(Duration::from_secs(10), started.child.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
    }
    fn fingerprint(pem: &str) -> String {
        let (rest, certificate) = x509_parser::pem::parse_x509_pem(pem.as_bytes()).unwrap();
        assert!(rest.iter().all(u8::is_ascii_whitespace));
        let der = certificate.contents;
        Sha256::digest(&der)
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect()
    }
    fn client(directory: &Path, started: &Started) -> reqwest::Client {
        let bytes = std::fs::read(directory.join("ccp-instance-tls.json")).unwrap();
        let bundle: Value = serde_json::from_slice(&bytes).unwrap();
        let ca = bundle["ca_certificate"].as_str().unwrap();
        assert_eq!(fingerprint(ca), started.ca);
        assert_eq!(
            fingerprint(bundle["server_certificate"].as_str().unwrap()),
            started.leaf
        );
        reqwest::Client::builder()
            .no_proxy()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .tls_built_in_root_certs(false)
            .add_root_certificate(reqwest::Certificate::from_pem(ca.as_bytes()).unwrap())
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap()
    }
    #[tokio::test]
    async fn actual_up_command_claims_over_pinned_tls_and_restarts_without_a_new_setup_link() {
        let directory = std::env::temp_dir().join(format!("ccp-up-command-{}", Uuid::new_v4()));
        let first = start(up(&directory)).await;
        let http = client(&directory, &first);
        assert_eq!(first.path, "/admin/setup");
        let status = http
            .post(format!("{}/api/v1/setup/status", first.origin))
            .header("origin", &first.origin)
            .header("x-ccp-csrf", "setup")
            .json(&json!({}))
            .send()
            .await
            .unwrap();
        assert_eq!(status.status(), 200);
        let pending: Value = status.json().await.unwrap();
        assert_eq!(pending["data"]["pending"], true);
        let body = json!({"operator":"CLI operator","workspace":"CLI workspace"});
        let response = http
            .post(format!("{}/api/v1/setup/claim", first.origin))
            .header("origin", &first.origin)
            .header("x-ccp-csrf", "setup")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let receipt: Value = response.json().await.unwrap();
        assert_eq!(
            receipt["data"]["instance_id"],
            pending["data"]["instance_id"]
        );
        let ca = first.ca.clone();
        stop(first).await;
        let second = start(up(&directory)).await;
        assert_eq!(second.path, "/admin");
        assert_eq!(second.ca, ca);
        let http = client(&directory, &second);
        let response = http
            .post(format!("{}/api/v1/admin/session/login", second.origin))
            .header("origin", &second.origin)
            .header("x-ccp-csrf", "login")
            .json(&json!({"key":receipt["data"]["workspace_owner_key"]["secret"]}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert!(response.headers().contains_key("set-cookie"));
        stop(second).await;
        std::fs::remove_dir_all(directory).unwrap();
    }
}
