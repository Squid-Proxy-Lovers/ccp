// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panel_negotiates_only_the_embedded_script_and_stylesheet() {
    let f = Fixture::new().await;
    let client = f.public_client();
    let panel = PathBuf::from(env!("OUT_DIR")).join("panel");
    for name in ["app.js", "app.css"] {
        let url = f.url(&format!("/admin/{name}"));
        let plain = client.get(&url).send().await.unwrap();
        assert_eq!(plain.status(), 200);
        let headers = plain.headers().clone();
        assert!(!headers.contains_key("content-encoding"));
        let bytes = plain.bytes().await.unwrap();
        assert_eq!(bytes.as_ref(), std::fs::read(panel.join(name)).unwrap());

        let sidecar = std::fs::read(panel.join(format!("{name}.gz"))).unwrap();
        if !sidecar.is_empty() {
            assert_eq!(headers["vary"], "Accept-Encoding");
            assert!(sidecar.starts_with(&[0x1f, 0x8b, 8]));
            assert!(sidecar.len() < bytes.len());
            assert!(sidecar.ends_with(&u32::try_from(bytes.len()).unwrap().to_le_bytes()));
        }
        for (value, accepts) in [
            ("br, GZIP;q=0.8", true),
            ("gzip;q=0, *", false),
            ("gzip;q=invalid", false),
        ] {
            let response = client
                .get(&url)
                .header("accept-encoding", value)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            for key in [
                "content-type",
                "cache-control",
                "content-security-policy",
                "x-content-type-options",
                "vary",
            ] {
                assert_eq!(response.headers().get(key), headers.get(key));
            }
            if accepts && !sidecar.is_empty() {
                assert_eq!(response.headers()["content-encoding"], "gzip");
                assert_eq!(response.bytes().await.unwrap().as_ref(), sidecar);
            } else {
                assert!(!response.headers().contains_key("content-encoding"));
                assert_eq!(response.bytes().await.unwrap(), bytes);
            }
        }
        let direct = client.get(format!("{url}.gz")).send().await.unwrap();
        assert_eq!(direct.status(), 404);
    }
    for path in ["/admin/", "/admin/theme.js", "/admin/favicon.svg"] {
        let response = client
            .get(f.url(path))
            .header("accept-encoding", "gzip")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert!(!response.headers().contains_key("content-encoding"));
        assert!(!response.headers().contains_key("vary"));
    }
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panel_assets_are_bundled_public_https_only_and_locked_down() {
    let f = Fixture::new().await;
    for (path, mime) in [
        ("/admin", "text/html"),
        ("/admin/", "text/html"),
        ("/admin/setup", "text/html"),
        ("/join", "text/html"),
        ("/admin/app.css", "text/css"),
        ("/admin/app.js", "text/javascript"),
        ("/admin/theme.js", "text/javascript"),
        ("/admin/favicon.svg", "image/svg+xml"),
        ("/admin/squid-smoke.png", "image/png"),
        ("/admin/paper-shaders-license.txt", "text/plain"),
        (
            "/admin/fonts/instrument-sans-latin-wght-normal.woff2",
            "font/woff2",
        ),
        (
            "/admin/fonts/instrument-sans-latin-ext-wght-normal.woff2",
            "font/woff2",
        ),
        (
            "/admin/fonts/jetbrains-mono-latin-wght-normal.woff2",
            "font/woff2",
        ),
        (
            "/admin/fonts/jetbrains-mono-latin-ext-wght-normal.woff2",
            "font/woff2",
        ),
    ] {
        let response = f.public_client().get(f.url(path)).send().await.unwrap();
        assert_eq!(response.status(), 200);
        let headers = response.headers();
        assert!(headers["content-type"].to_str().unwrap().starts_with(mime));
        assert_eq!(headers["cache-control"], "no-store");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert_eq!(headers["referrer-policy"], "no-referrer");
        assert_eq!(headers["x-frame-options"], "DENY");
        assert_eq!(headers["cross-origin-opener-policy"], "same-origin");
        assert!(!headers.contains_key("set-cookie"));
        assert!(!headers.contains_key("access-control-allow-origin"));
        let csp = headers["content-security-policy"].to_str().unwrap();
        for directive in [
            "default-src 'none'",
            "script-src 'self'",
            "style-src 'self'",
            "font-src 'self'",
            "img-src 'self'",
            "connect-src 'self'",
            "frame-ancestors 'none'",
            "base-uri 'none'",
            "form-action 'none'",
        ] {
            assert!(csp.contains(directive));
        }
        assert!(!csp.contains("unsafe-inline"));
        let bytes = response.bytes().await.unwrap();
        if mime == "image/png" {
            assert_eq!(
                bytes.as_ref(),
                include_bytes!("../../web/public/squid-smoke.png")
            );
        }
        let body = String::from_utf8_lossy(&bytes);
        assert!(!body.is_empty());
        assert!(!body.contains(f.setup.owner_key.secret()));
        assert!(!body.contains(&f.setup.workspace_id.to_string()));
        if path == "/admin/app.js" {
            assert!(!body.contains("# Set up a server"));
            assert!(!body.contains("# Join a workspace"));
            assert!(!body.contains("# Use your workspace"));
        }
    }
    let (receipt, key) = f.enroll().await;
    let private = f.private_client(receipt["certificate_pem"].as_str().unwrap(), &key);
    for path in [
        "/admin",
        "/admin/app.js",
        "/admin/squid-smoke.png",
        "/admin/guides/server",
        "/admin/guides/join",
        "/admin/guides/use",
    ] {
        json_reply(private.get(f.mtls(path)).send().await.unwrap(), 404).await;
    }
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panel_rejects_queries_unknown_paths_and_non_get_requests() {
    let f = Fixture::new().await;
    for path in [
        "/admin?key=PRIVATE_QUERY",
        "/admin/?key=PRIVATE_QUERY",
        "/admin/guides/server?key=PRIVATE_QUERY",
        "/admin/guides/join?key=PRIVATE_QUERY",
        "/admin/guides/use?key=PRIVATE_QUERY",
    ] {
        let response = f.public_client().get(f.url(path)).send().await.unwrap();
        let value = json_reply(response, 400).await;
        assert!(!value.to_string().contains("PRIVATE_QUERY"));
    }
    for path in [
        "/admin/missing.js",
        "/admin/guides/",
        "/admin/guides/server",
        "/admin/guides/join",
        "/admin/guides/use",
        "/admin/guides/missing",
        "/admin/guides/server/extra",
    ] {
        json_reply(
            f.public_client().get(f.url(path)).send().await.unwrap(),
            404,
        )
        .await;
    }
    for path in ["/admin", "/admin/guides/server"] {
        let response = f
            .public_client()
            .post(f.url(path))
            .json(&json!({}))
            .send()
            .await
            .unwrap();
        json_reply(response, 405).await;
    }
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panel_cookie_human_edits_history_conflicts_and_archive_privacy_use_real_store() {
    let f = Fixture::new().await;
    let (cookie, session) = login(&f, f.setup.owner_key.secret(), None).await;
    let csrf = session["csrf_token"].as_str().unwrap();
    let ws = f.setup.workspace_id.to_string();
    let shelf = post(
        &f,
        &cookie,
        csrf,
        "/api/v1/content/shelves/create",
        &json!({"workspace_id":ws,"name":"human","description":""}),
        200,
    )
    .await;
    let book = post(
        &f,
        &cookie,
        csrf,
        "/api/v1/content/books/create",
        &json!({"workspace_id":ws,"shelf_id":shelf["data"]["id"],"name":"notes","description":""}),
        200,
    )
    .await;
    let create = json!({"workspace_id":ws,"operation_id":Uuid::new_v4().to_string(),"agent":null,"change":{"action":"create","book_id":book["data"]["id"],"name":"entry","content":{"text":"first","description":"human entry","labels":["review"]}}});
    let first = post(
        &f,
        &cookie,
        csrf,
        "/api/v1/content/entries/mutate",
        &create,
        200,
    )
    .await;
    assert_eq!(
        post(
            &f,
            &cookie,
            csrf,
            "/api/v1/content/entries/mutate",
            &create,
            200
        )
        .await,
        first
    );
    let id = first["data"]["entry_id"].clone();
    let revise = json!({"workspace_id":ws,"operation_id":Uuid::new_v4().to_string(),"agent":null,"change":{"action":"revise","entry_id":id,"expected_revision":1,"content":{"text":"second","description":"revised","labels":[]}}});
    assert_eq!(
        post(
            &f,
            &cookie,
            csrf,
            "/api/v1/content/entries/mutate",
            &revise,
            200
        )
        .await["data"]["revision"],
        2
    );
    let mut stale = revise.clone();
    stale["operation_id"] = json!(Uuid::new_v4().to_string());
    code(
        &post(
            &f,
            &cookie,
            csrf,
            "/api/v1/content/entries/mutate",
            &stale,
            409,
        )
        .await,
        "content_conflict",
    );
    verify_history_and_archive(&f, &cookie, csrf, &ws, id).await;
    f.finish().await;
}

async fn verify_history_and_archive(f: &Fixture, cookie: &str, csrf: &str, ws: &str, id: Value) {
    let target = json!({"workspace_id":ws,"entry_id":id,"revision":1});
    let snapshot = post(f, cookie, csrf, "/api/v1/content/entries/get", &target, 200).await;
    assert_eq!(snapshot["data"]["content"]["text"], "first");
    assert!(snapshot["data"]["entry"]["owner_client_id"].is_null());
    assert_eq!(snapshot["data"]["revision"]["actor"]["kind"], "admin_key");
    assert_eq!(
        snapshot["data"]["revision"]["actor"]["id"],
        f.setup.owner_key.id.to_string()
    );
    let history = json!({"workspace_id":ws,"entry_id":id,"after":null,"limit":32});
    assert_eq!(
        post(
            f,
            cookie,
            csrf,
            "/api/v1/content/entries/history",
            &history,
            200
        )
        .await["data"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let archive = json!({"workspace_id":ws,"operation_id":Uuid::new_v4().to_string(),"agent":null,"change":{"action":"archive","entry_id":id,"expected_revision":2}});
    post(
        f,
        cookie,
        csrf,
        "/api/v1/content/entries/mutate",
        &archive,
        200,
    )
    .await;
    post(f, cookie, csrf, "/api/v1/content/entries/get", &target, 404).await;
    post(
        f,
        cookie,
        csrf,
        "/api/v1/content/entries/history",
        &history,
        404,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn runtime_details_are_read_only_and_for_instance_sessions_only() {
    let f = Fixture::new().await;
    let client = f.public_client();
    let path = "/api/v1/admin/server-info";
    let (owner, _) = login(&f, f.setup.owner_key.secret(), None).await;
    let (cookie, session) = login(&f, f.setup.instance_key.secret(), None).await;
    let get = || client.get(f.url(path));
    json_reply(get().send().await.unwrap(), 401).await;
    json_reply(get().header("cookie", &owner).send().await.unwrap(), 403).await;
    let result = json_reply(get().header("cookie", &cookie).send().await.unwrap(), 200).await;
    let info = &result["data"];
    assert_eq!(info["instance_id"], session["instance_id"]);
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        info["https_port"],
        url::Url::parse(&f.url(path)).unwrap().port().unwrap()
    );
    assert!(info["mtls_port"].as_u64().unwrap() > 0);
    assert!(info["connection_limit"].as_u64().unwrap() > 0);
    assert!(info["websocket_tunnels"].is_boolean());
    assert!(info["names"].is_array());
    for field in ["server_sha256", "ca_sha256"] {
        assert!(info[field].as_str().is_some_and(|value| !value.is_empty()));
    }
    assert_eq!(info.as_object().unwrap().len(), 11);
    post(
        &f,
        &cookie,
        session["csrf_token"].as_str().unwrap(),
        path,
        &json!({}),
        405,
    )
    .await;
}
