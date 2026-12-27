// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{
    Result, Session, UNKNOWN, api,
    args::{Invitation, Role},
    files, network, output,
};
use crate::workspace::crypto;
use protocol::{enrollment_link::EnrollmentLink, workspace::invitation_links as link};
use sha2::{Digest, Sha256};
use std::{io::Write, path::PathBuf};
use uuid::Uuid;

impl Session {
    pub(super) async fn invitations(&self, args: Invitation) -> Result<String> {
        match args {
            Invitation::List(page) => {
                let request = self.post("admin/invitations/list", page.request());
                output(self.send::<api::Invitations>(request, false).await?)
            }
            Invitation::Enrollment(workspace) => {
                let request = self.post("admin/enrollment/status", workspace.target());
                let status: api::InitialEnrollmentStatus = self.send(request, false).await?;
                if status.workspace_id != workspace.workspace_id.to_string() {
                    return Err("workspace_mismatch");
                }
                output(status)
            }
            Invitation::Revoke {
                workspace,
                invitation_id,
                ..
            } => {
                let request = self.post(
                    "admin/invitations/revoke",
                    api::InvitationTarget {
                        workspace_id: workspace.workspace_id.to_string(),
                        invitation_id: invitation_id.to_string(),
                    },
                );
                let receipt: api::OperationComplete = self.send(request, true).await?;
                if !receipt.completed {
                    return Err(UNKNOWN);
                }
                output(receipt)
            }
            Invitation::Link {
                workspace,
                role,
                link_out,
                mtls_origin,
                ..
            } => {
                self.link(workspace.workspace_id, role, link_out, mtls_origin)
                    .await
            }
        }
    }

    async fn link(
        &self,
        workspace: Uuid,
        role: Role,
        path: Option<PathBuf>,
        mtls_origin: Option<String>,
    ) -> Result<String> {
        let ca = crypto::ca_der(&self.trust.ca_pem).map_err(|_error| "invalid_trust")?;
        let pin: [u8; 32] = Sha256::digest(ca).into();
        let body = link::Issue {
            workspace_id: workspace.to_string(),
            role: match role {
                Role::Read => api::Role::Read,
                Role::ReadWrite => api::Role::ReadWrite,
            },
            admission: link::Admission::Individual {},
            lifetime: link::Lifetime::Short {},
            https_origin: Some(self.trust.https_origin.clone()),
            mtls_origin: mtls_origin
                .as_deref()
                .map(network::origin)
                .transpose()
                .map_err(|_error| "invalid_mtls_origin")?,
        };
        let file = path.as_deref().map(files::reserve).transpose()?;
        let request = self.post("admin/invitations/link", &body);
        let issued: link::Issued = self.send(request, true).await?;
        let parsed = EnrollmentLink::parse(&issued.enrollment_link).map_err(|_error| UNKNOWN)?;
        let target = parsed.target();
        if target.workspace_id != workspace
            || target.workspace_name != issued.workspace_name
            || target.https_origin != self.trust.https_origin
            || body
                .mtls_origin
                .is_some_and(|origin| origin != target.mtls_origin)
            || target.instance_id.to_string() != self.trust.instance_id
            || target.ca_sha256 != pin
            || issued.workspace_id != body.workspace_id
            || issued.max_uses != Some(1)
            || issued.expires_at.is_none()
            || crypto::canonical_id(&issued.invitation_id).is_err()
        {
            return Err(UNKNOWN);
        }
        // Explicit allowlist: never serialize Issued into the command result.
        let receipt = output(serde_json::json!({
            "invitation_id": issued.invitation_id,
            "workspace_id": issued.workspace_id,
            "workspace_name": issued.workspace_name,
            "expires_at": issued.expires_at,
            "max_uses": issued.max_uses,
        }))?;
        if let Some(mut file) = file {
            writeln!(file, "{}", parsed.to_uri())
                .and_then(|()| file.sync_all())
                .map_err(|_error| "link_issued_export_failed_verify_and_revoke")?;
        }
        Ok(receipt)
    }
}
