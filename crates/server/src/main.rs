// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Stdio;
use uuid::Uuid;

use anyhow::Context;
use clap::{Args, Parser, Subcommand, ValueEnum};

const SERVER_INPUT_FORMATS: &str = r#"Input formats:
  server <session-name>
  server -- <session-name>   (a native session named like a command, such as up or update)
  server update [--check]
  server issue-token <session> <read|read_write|admin> [--ttl <seconds>]
  server health <session>
  server up --data-dir <DIR> [--name <DNS_OR_IP>] [--https-listen <ADDR>] [--mtls-listen <ADDR>] [--open]
  server workspace-serve --data-dir <DIR> [--activate-workspace] [--https-listen <ADDR>] [--mtls-listen <ADDR>]
  server workspace-init --data-dir <DIR> --operator <NAME> --workspace <NAME>
  server workspace-tls-init --data-dir <DIR> --name <DNS_OR_IP> [--name <DNS_OR_IP>...]
  server workspace-tls-info --data-dir <DIR>
  server workspace-tls-renew --data-dir <DIR> [--name <DNS_OR_IP>...]
  server legacy-inspect --data-dir <DIR>
  server legacy-convert --data-dir <DIR> --destination <NEW_DIR> --expect-source-sha256 <HEX> --operator <NAME> --confirm-offline
  server admin-info --data-dir <DIR>
  server reset-instance-key --data-dir <DIR> --principal <UUID> [--ttl-seconds <SECONDS>]
  server reset-owner-key --data-dir <DIR> --workspace <UUID> [--ttl-seconds <SECONDS>]"#;

#[derive(Parser)]
#[command(name = "server", args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[arg(value_name = "session-name")]
    session_name: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Start a local workspace instance, with setup on its first boot.
    Up(UpArgs),
    IssueToken(IssueTokenArgs),
    Health(HealthArgs),
    WorkspaceInit(WorkspaceInitArgs),
    WorkspaceServe(WorkspaceServeArgs),
    AdminInfo(LocalDataArgs),
    /// Observe a stopped native database; never converts or modifies its source.
    LegacyInspect(LocalDataArgs),
    /// Convert an offline native schema-2 source into a new workspace instance.
    LegacyConvert(LegacyConvertArgs),
    WorkspaceTlsInit(WorkspaceTlsArgs),
    WorkspaceTlsInfo(LocalDataArgs),
    WorkspaceTlsRenew(WorkspaceTlsRenewArgs),
    ResetInstanceKey(ResetInstanceArgs),
    ResetOwnerKey(ResetOwnerArgs),
    /// Install the latest CCP server release.
    ///
    /// To start a native session named update instead, run: server -- update
    Update(UpdateArgs),
}

#[derive(Args)]
struct UpdateArgs {
    /// Report whether a newer release is available without installing it.
    #[arg(long)]
    check: bool,
}

#[derive(Args)]
struct HealthArgs {
    #[arg(value_name = "session")]
    session: String,
}

#[derive(Args)]
struct IssueTokenArgs {
    #[arg(value_name = "session")]
    session: String,
    #[arg(value_name = "read|read_write|admin")]
    access_level: AccessLevel,
    #[arg(long, value_name = "seconds")]
    ttl: Option<u64>,
}

#[derive(Args)]
struct LocalDataArgs {
    #[arg(long, value_name = "DIR")]
    data_dir: PathBuf,
}

#[derive(Args)]
struct LegacyConvertArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(long, value_name = "NEW_DIR")]
    destination: PathBuf,
    #[arg(long, value_name = "HEX")]
    expect_source_sha256: String,
    #[arg(
        long,
        value_name = "NAME",
        help = "Create this new global administrator as the initial owner of every imported workspace"
    )]
    operator: String,
    #[arg(
        long,
        help = "Confirm that the producing server and tools are stopped; retain the complete source and matching binary"
    )]
    confirm_offline: bool,
}

#[derive(Args)]
struct UpArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(long = "name", value_name = "DNS_OR_IP")]
    names: Vec<String>,
    #[arg(long, default_value = "127.0.0.1:8443")]
    https_listen: SocketAddr,
    #[arg(long, default_value = "127.0.0.1:8444")]
    mtls_listen: SocketAddr,
    /// Open the local admin panel in your browser on a macOS or Linux desktop.
    #[arg(long)]
    open: bool,
}

#[derive(Args)]
struct WorkspaceServeArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(
        long,
        help = "Persist workspace mode; native access will then be refused"
    )]
    activate_workspace: bool,
    #[arg(long, default_value = "127.0.0.1:8443")]
    https_listen: SocketAddr,
    #[arg(long, default_value = "127.0.0.1:8444")]
    mtls_listen: SocketAddr,
    #[arg(
        long,
        help = "Enable fixed-path WebSocket carriers for end-to-end CCP TLS on the HTTPS listener"
    )]
    websocket_tunnels: bool,
}

#[derive(Args)]
struct WorkspaceInitArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(long, value_name = "NAME")]
    operator: String,
    #[arg(long, value_name = "NAME")]
    workspace: String,
}

#[derive(Args)]
struct WorkspaceTlsArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(long = "name", value_name = "DNS_OR_IP", required = true)]
    names: Vec<String>,
}

#[derive(Args)]
struct WorkspaceTlsRenewArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(long = "name", value_name = "DNS_OR_IP")]
    names: Vec<String>,
}

#[derive(Args)]
struct ResetInstanceArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(long, value_name = "UUID")]
    principal: Uuid,
    #[arg(long, value_name = "SECONDS")]
    ttl_seconds: Option<u64>,
}

#[derive(Args)]
struct ResetOwnerArgs {
    #[command(flatten)]
    data: LocalDataArgs,
    #[arg(long, value_name = "UUID")]
    workspace: Uuid,
    #[arg(long, value_name = "SECONDS")]
    ttl_seconds: Option<u64>,
}

#[derive(Clone, ValueEnum)]
enum AccessLevel {
    Read,
    #[value(name = "read_write")]
    ReadWrite,
    Admin,
}

impl AccessLevel {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ReadWrite => "read_write",
            Self::Admin => "admin",
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = parse_cli();

    if let Some(command) = cli.command {
        return execute_command(command).await;
    }

    server::run_server(
        cli.session_name
            .as_deref()
            .context("clap should require a session name when no subcommand is present")?,
    )
    .await
}

async fn execute_command(command: Command) -> anyhow::Result<()> {
    match command {
        Command::Up(args) => serve_up(args).await,
        Command::WorkspaceServe(args) => serve_workspace(args).await,
        Command::IssueToken(args) => print_json(&server::init::issue_enrollment_token(
            &args.session,
            args.access_level.as_str(),
            args.ttl,
        )?),
        Command::Health(args) => print_json(&server::init::check_server_health(&args.session)?),
        Command::WorkspaceInit(args) => {
            let result = server::local_admin::bootstrap(
                &args.data.data_dir,
                &args.operator,
                &args.workspace,
            )?;
            print_json(&serde_json::json!({
                "instance_id": result.instance_id.to_string(),
                "workspace_id": result.workspace_id.to_string(),
                "principal_id": result.instance_key.principal_id.to_string(),
                "instance_admin_key": {"id": result.instance_key.id.to_string(), "secret": result.instance_key.secret()},
                "workspace_owner_key": {"id": result.owner_key.id.to_string(), "secret": result.owner_key.secret()}
            }))
        }
        Command::WorkspaceTlsInit(args) => print_json(&server::instance_tls::initialize(
            &args.data.data_dir,
            &args.names,
        )?),
        Command::WorkspaceTlsRenew(args) => {
            let names = if args.names.is_empty() {
                None
            } else {
                Some(args.names.as_slice())
            };
            print_json(&server::instance_tls::renew(&args.data.data_dir, names)?)
        }
        Command::WorkspaceTlsInfo(args) => print_json(&server::instance_tls::info(&args.data_dir)?),
        Command::LegacyInspect(args) => {
            print_json(&server::legacy_inspection::inspect(&args.data_dir)?)
        }
        Command::LegacyConvert(args) => print_conversion(server::native_conversion::convert(
            &server::native_conversion::ConversionOptions {
                data_dir: args.data.data_dir,
                destination: args.destination,
                expected_source_sha256: args.expect_source_sha256,
                operator: args.operator,
                confirm_offline: args.confirm_offline,
            },
        )?),
        Command::AdminInfo(args) => print_json(&server::local_admin::info(&args.data_dir)?),
        Command::ResetInstanceKey(args) => print_reset(server::local_admin::reset_key(
            &args.data.data_dir,
            server::foundation::LocalKeyTarget::InstancePrincipal(args.principal),
            args.ttl_seconds,
        )?),
        Command::ResetOwnerKey(args) => print_reset(server::local_admin::reset_key(
            &args.data.data_dir,
            server::foundation::LocalKeyTarget::WorkspaceOwner(args.workspace),
            args.ttl_seconds,
        )?),
        Command::Update(args) => {
            ccp_update::run_cli(ccp_update::Component::Server, args.check).await
        }
    }
}

async fn serve_up(args: UpArgs) -> anyhow::Result<()> {
    let (server, setup_pending) =
        server::workspace_http::WorkspaceServer::up(server::workspace_http::UpConfig {
            data_dir: args.data.data_dir,
            names: args.names,
            https_listen: args.https_listen,
            mtls_listen: args.mtls_listen,
        })
        .await?;
    let origin = server.panel_origin()?;
    let path = if setup_pending {
        "/admin/setup"
    } else {
        "/admin"
    };
    let panel = format!("{origin}{path}");
    println!("Open: {panel}");
    for (label, value) in [
        ("CA SHA-256", server.ca_fingerprint()),
        (
            "Server leaf SHA-256",
            server.trust_info().server_sha256.as_str(),
        ),
    ] {
        let fingerprint = value
            .as_bytes()
            .chunks(2)
            .map(std::str::from_utf8)
            .collect::<Result<Vec<_>, _>>()?
            .join(":");
        println!("{label}: {fingerprint}");
    }
    println!(
        "Local CA trust is not installed automatically. Compare the server certificate fingerprint in your browser before setup."
    );
    io::stdout().flush()?;
    let opener = if args.open {
        local_opener(
            server.startup()?.https_address,
            &origin,
            std::env::consts::OS,
            |key| std::env::var_os(key).is_some_and(|value| !value.is_empty()),
        )
    } else {
        None
    };
    let running = server.run_until(async {
        tokio::signal::ctrl_c()
            .await
            .context("cannot listen for shutdown")
    });
    if let Some(program) = opener {
        run_with_browser(running, program, &panel).await?;
    } else {
        running.await?;
    }
    Ok(())
}

fn local_opener(
    bound: SocketAddr,
    origin: &str,
    os: &str,
    present: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    // panel_origin can use a configured DNS name. Only launch the listener's
    // own loopback URL or its localhost equivalent, including the bound port.
    if !bound.ip().is_loopback()
        || (origin != format!("https://{bound}")
            && origin != format!("https://localhost:{}", bound.port()))
        || ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
            .into_iter()
            .any(&present)
    {
        return None;
    }
    match os {
        "macos" => Some("open"),
        "linux" if present("DISPLAY") || present("WAYLAND_DISPLAY") => Some("xdg-open"),
        _ => None,
    }
}

async fn run_with_browser<T>(running: impl Future<Output = T>, program: &str, panel: &str) -> T {
    let child = tokio::process::Command::new(program)
        .arg(panel)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = child else {
        eprintln!("Could not start the browser. Open the printed URL manually.");
        return running.await;
    };

    // Some desktop helpers stay attached to the browser. Serve immediately,
    // and reap the helper even if the server stops before it exits.
    tokio::pin!(running);
    tokio::select! {
        result = &mut running => {
            if let Err(error) = child.kill().await {
                eprintln!("Could not stop the browser helper: {error}");
            }
            result
        }
        status = child.wait() => {
            if !status.is_ok_and(|status| status.success()) {
                eprintln!("Could not open the browser. Open the printed URL manually.");
            }
            running.await
        }
    }
}

async fn serve_workspace(args: WorkspaceServeArgs) -> anyhow::Result<()> {
    let server = server::workspace_http::WorkspaceServer::bind(server::workspace_http::Config {
        data_dir: args.data.data_dir,
        https_listen: args.https_listen,
        mtls_listen: args.mtls_listen,
        activate_workspace: args.activate_workspace,
    })
    .await?
    .with_websocket_tunnels(args.websocket_tunnels);
    print_json(&server.startup()?)?;
    let report = server
        .run_until(async {
            tokio::signal::ctrl_c()
                .await
                .context("cannot listen for shutdown")
        })
        .await?;
    print_json(&report)
}

fn print_reset(result: server::foundation::LocalKeyReset) -> anyhow::Result<()> {
    let workspace = match result.scope {
        server::foundation::AdminKeyScope::Instance => None,
        server::foundation::AdminKeyScope::Workspace(id) => Some(id.to_string()),
    };
    print_json(&serde_json::json!({
        "principal_id": result.key.principal_id.to_string(), "workspace_id": workspace,
        "key_id": result.key.id.to_string(), "secret": result.key.secret(),
        "expires_at": result.expires_at, "revoked_keys": result.revoked_keys
    }))
}

fn print_conversion(result: server::native_conversion::ConversionResult) -> anyhow::Result<()> {
    let workspaces=result.workspaces.iter().map(|w|serde_json::json!({
        "workspace_id":w.id.to_string(),"name":w.name,"owner_key_id":w.owner_key.id.to_string(),"owner_key":w.owner_key.secret()
    })).collect::<Vec<_>>();
    print_json(&serde_json::json!({"receipt":result.receipt,
        "principal_id":result.instance_key.principal_id.to_string(),
        "instance_admin_key":{"id":result.instance_key.id.to_string(),"secret":result.instance_key.secret()},
        "workspaces":workspaces
    })).map_err(|_error|server::native_conversion::ConversionError::PublicationUnconfirmed.into())
}

fn print_json(value: &impl serde::Serialize) -> anyhow::Result<()> {
    let serialized = serde_json::to_string_pretty(value)?;
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{serialized}")?;
    stdout.flush()?;
    Ok(())
}

fn parse_cli() -> Cli {
    // simple helper to parse the cli arguments
    match Cli::try_parse() {
        Ok(cli) => {
            if cli.command.is_none() && cli.session_name.is_none() {
                eprintln!("{SERVER_INPUT_FORMATS}");
                std::process::exit(2);
            }
            cli
        }
        Err(error) => exit_with_cli_error(error, SERVER_INPUT_FORMATS),
    }
}

fn exit_with_cli_error(error: clap::Error, input_formats: &str) -> ! {
    // exit with an error code and print the input formats
    // Input formats:
    //     server <session-name>
    //     server issue-token <session> <read|read_write> [--ttl <seconds>]
    let use_stderr = error.use_stderr();
    let exit_code = error.exit_code();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "printing help is best effort when the terminal has closed"
    )]
    let _ = error.print();
    if use_stderr {
        let mut stderr = io::stderr();
        #[expect(
            clippy::let_underscore_must_use,
            reason = "printing help is best effort when the terminal has closed"
        )]
        let _ = writeln!(stderr, "\n{input_formats}");
    } else {
        let mut stdout = io::stdout();
        #[expect(
            clippy::let_underscore_must_use,
            reason = "printing help is best effort when the terminal has closed"
        )]
        let _ = writeln!(stdout, "\n{input_formats}");
    }
    std::process::exit(exit_code);
}

#[cfg(test)]
mod up_cli_tests {
    use super::*;
    #[test]
    fn explicit_terminator_keeps_native_session_named_up_accessible() {
        let cli = Cli::try_parse_from(["server", "--", "up"]).unwrap();
        assert!(cli.command.is_none());
        assert_eq!(cli.session_name.as_deref(), Some("up"));
    }
    #[test]
    fn up_defaults_are_local_and_existing_workspace_serve_remains_separate() {
        let cli = Cli::try_parse_from(["server", "up", "--data-dir", "test-data"]).unwrap();
        let Some(Command::Up(args)) = cli.command else {
            panic!("expected up")
        };
        assert_eq!(args.https_listen, "127.0.0.1:8443".parse().unwrap());
        assert_eq!(args.mtls_listen, "127.0.0.1:8444".parse().unwrap());
        assert!(args.names.is_empty());
        assert!(!args.open);
        assert!(matches!(
            Cli::try_parse_from(["server", "workspace-serve", "--data-dir", "test-data"])
                .unwrap()
                .command,
            Some(Command::WorkspaceServe(_))
        ));
    }

    #[test]
    fn browser_requires_a_local_listener_and_its_own_local_origin() {
        let bound = "127.0.0.1:8123".parse().unwrap();
        let opener = |addr, origin: &str| local_opener(addr, origin, "macos", |_| false);
        assert_eq!(opener(bound, "https://localhost:8123"), Some("open"));
        assert_eq!(opener(bound, "https://127.0.0.1:8123"), Some("open"));
        assert_eq!(
            opener("[::1]:8443".parse().unwrap(), "https://[::1]:8443"),
            Some("open")
        );
        for address in ["0.0.0.0:8123", "[::]:8123", "192.0.2.1:8123"] {
            assert_eq!(
                opener(address.parse().unwrap(), "https://localhost:8123"),
                None
            );
        }
        for origin in [
            "https://example.org:8123",
            "https://localhost.example.org:8123",
            "https://localhost:8080",
            "https://localhost:8123#fragment",
            "http://localhost:8123",
        ] {
            assert_eq!(opener(bound, origin), None);
        }
    }

    #[test]
    fn browser_skips_ssh_and_headless_linux() {
        let bound = "127.0.0.1:8443".parse().unwrap();
        let opener = |os, vars: &[&str]| {
            local_opener(bound, "https://localhost:8443", os, |key| {
                vars.contains(&key)
            })
        };
        assert_eq!(opener("linux", &["WAYLAND_DISPLAY"]), Some("xdg-open"));
        assert_eq!(opener("linux", &["DISPLAY"]), Some("xdg-open"));
        assert_eq!(opener("linux", &[]), None);
        assert_eq!(opener("windows", &["DISPLAY"]), None);
        for session in ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"] {
            assert_eq!(opener("linux", &["DISPLAY", session]), None);
            assert_eq!(opener("macos", &[session]), None);
        }
    }

    #[tokio::test]
    async fn missing_opener_still_runs_the_service() {
        let service = async { "served" };
        assert_eq!(
            run_with_browser(service, "", "https://localhost:8443/admin").await,
            "served"
        );
    }
}

#[cfg(test)]
mod update_cli_tests {
    use super::*;
    #[test]
    fn update_installs_by_default_and_check_only_reports() {
        let Some(Command::Update(args)) =
            Cli::try_parse_from(["server", "update"]).unwrap().command
        else {
            panic!("expected update")
        };
        assert!(!args.check);
        let Some(Command::Update(args)) = Cli::try_parse_from(["server", "update", "--check"])
            .unwrap()
            .command
        else {
            panic!("expected update --check")
        };
        assert!(args.check);
    }
    #[test]
    fn update_takes_no_session_or_data_directory() {
        for extra in [&["my-session"][..], &["--data-dir", "test-data"]] {
            let error = Cli::try_parse_from(["server", "update"].iter().chain(extra))
                .err()
                .unwrap();
            assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
        }
    }
    #[test]
    fn explicit_terminator_keeps_native_session_named_update_accessible() {
        let cli = Cli::try_parse_from(["server", "--", "update"]).unwrap();
        assert!(cli.command.is_none());
        assert_eq!(cli.session_name.as_deref(), Some("update"));
        let cli = Cli::try_parse_from(["server", "updates"]).unwrap();
        assert!(cli.command.is_none());
        assert_eq!(cli.session_name.as_deref(), Some("updates"));
    }
    #[test]
    fn input_formats_document_update_and_the_session_escape() {
        assert!(SERVER_INPUT_FORMATS.contains("server update [--check]"));
        assert!(SERVER_INPUT_FORMATS.contains("server -- <session-name>"));
    }
}
