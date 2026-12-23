// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Private stdio transport for repeated workspace reads. A worker never
//! retains an open profile, selection or lease between commands.

use super::{Command, WorkspaceArgs, dispatch};
use anyhow::{Context, bail};
use clap::Parser;
use std::io::{BufRead, Read, Write};
use std::path::Path;

const FRAME_LIMIT: u64 = 64 * 1024;

pub(super) async fn serve(profile: &Path) -> anyhow::Result<()> {
    if !profile.is_absolute() {
        bail!("expected an absolute workspace profile");
    }
    super::super::network::with_read_pool(async {
        let stdin = std::io::stdin();
        let mut input = std::io::BufReader::new(stdin);
        let mut stdout = std::io::stdout();
        writeln!(stdout, "CCP-READ/3")?;
        stdout.flush()?;
        while let Some((id, command)) = receive(&mut input, profile)? {
            // Prefix the handler's compact JSON line with the request number
            // so a late or duplicate response cannot satisfy a different read.
            write!(stdout, "{id} ")?;
            let result = match command {
                Command::Mail {
                    profile,
                    request_file,
                } => super::mail(&profile, &request_file, true).await,
                other => dispatch(other).await,
            };
            if result.is_err() {
                writeln!(stdout, "null")?;
            }
            stdout.flush()?;
        }
        Ok(())
    })
    .await
}

pub(super) fn mail_read(command: &protocol::workspace::mail::Command) -> bool {
    use protocol::workspace::mail::Command as Mail;
    matches!(
        command,
        Mail::List | Mail::Presence | Mail::Board | Mail::Poll { .. } | Mail::Thread { .. }
    )
}

fn receive(input: &mut impl BufRead, profile: &Path) -> anyhow::Result<Option<(u64, Command)>> {
    let mut frame = Vec::new();
    if input.take(FRAME_LIMIT).read_until(b'\n', &mut frame)? == 0 {
        return Ok(None);
    }
    if frame.last() != Some(&b'\n') {
        bail!("incomplete or oversized reader request");
    }
    let (id, arguments): (u64, Vec<String>) =
        serde_json::from_slice(&frame).context("invalid reader request")?;
    let args =
        WorkspaceArgs::try_parse_from(std::iter::once("workspace".to_owned()).chain(arguments))
            .map_err(|_invalid| anyhow::anyhow!("invalid reader arguments"))?;
    let allowed = match &args.command {
        Command::Guidance {
            profile: requested, ..
        }
        | Command::Mail {
            profile: requested, ..
        }
        | Command::Workspaces {
            profile: requested, ..
        } => requested == profile,
        Command::Content { args } => args.is_read_for(profile),
        Command::Status { args } => args.is_read_for(profile),
        Command::Selection { args } => args.is_read_for(profile),
        _ => false,
    };
    if !allowed {
        bail!("expected a read for the configured profile");
    }
    Ok(Some((id, args.command)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> bool {
        let mut input = serde_json::to_vec(&(37_u64, arguments)).unwrap();
        input.push(b'\n');
        matches!(
            receive(&mut input.as_slice(), Path::new("office")),
            Ok(Some((37, _)))
        )
    }

    #[test]
    fn reader_checks_the_parsed_profile_and_operation_before_dispatch() {
        assert!(parse(&[
            "workspaces",
            "--limit",
            "10",
            "--profile",
            "office"
        ]));
        assert!(parse(&[
            "guidance",
            "--delivery-context",
            "--profile",
            "office"
        ]));
        for (area, action) in [
            ("content", "shelves"),
            ("status", "list"),
            ("selection", "target"),
        ] {
            assert!(parse(&[
                area,
                "--profile",
                "office",
                action,
                "--workspace-id",
                "id"
            ]));
            assert!(!parse(&[
                area,
                "--profile",
                "other",
                action,
                "--workspace-id",
                "id"
            ]));
        }
        for args in [
            &["guidance", "--profile", "other"][..],
            &["workspaces", "--profile", "other"],
            &["renew", "--profile", "office"],
            &["mcp-read", "--profile", "office"],
            &[
                "content",
                "--profile",
                "office",
                "mutate",
                "--request-file",
                "body",
            ],
            &[
                "content",
                "--profile",
                "office",
                "create-shelf",
                "--request-file",
                "body",
            ],
            &[
                "status",
                "--profile",
                "office",
                "mutate",
                "--request-file",
                "body",
            ],
            &[
                "selection",
                "--profile",
                "office",
                "init",
                "--selection-dir",
                "state",
            ],
            &["workspaces", "--profile", "office", "--limit", "501"],
        ] {
            assert!(!parse(args), "{args:?}");
        }
    }

    #[test]
    fn mail_reader_is_bound_to_the_profile_and_rejects_mutations() {
        use protocol::workspace::mail::{Activity, Command as Mail};
        assert!(parse(&[
            "mail",
            "--profile",
            "office",
            "--request-file",
            "private"
        ]));
        assert!(!parse(&[
            "mail",
            "--profile",
            "other",
            "--request-file",
            "private"
        ]));
        for command in [
            Mail::Poll { limit: 1 },
            Mail::Board,
            Mail::Presence,
            Mail::List,
            Mail::Thread {
                message_id: String::new(),
            },
        ] {
            assert!(mail_read(&command));
        }
        for command in [
            Mail::Register,
            Mail::Ack {
                message_id: String::new(),
            },
            Mail::Heartbeat {
                state: Activity::Idle,
            },
            Mail::Send {
                to: String::new(),
                body: String::new(),
                operation_id: String::new(),
            },
        ] {
            assert!(!mail_read(&command));
        }
    }

    #[test]
    fn only_complete_bounded_frames_are_dispatched() {
        let path = Path::new("office");
        assert!(receive(&mut std::io::empty(), path).unwrap().is_none());
        let mut bytes = Vec::new();
        bytes.extend_from_slice(br#"[37,["workspaces","--profile","office"]]"#);
        assert!(receive(&mut bytes.as_slice(), path).is_err());
        bytes.resize(usize::try_from(FRAME_LIMIT).unwrap(), b' ');
        bytes.push(b'\n');
        assert!(receive(&mut bytes.as_slice(), path).is_err());
        assert!(receive(&mut &b"invalid\n"[..], path).is_err());
    }
}
