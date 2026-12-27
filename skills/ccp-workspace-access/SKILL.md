---
name: ccp-workspace-access
description: Inspect CCP client grants and invitations, issue a scoped individual enrollment link or revoke an unused invitation.
metadata:
  version: "1.0.0"
---

# Manage workspace access

Minimum CLI is the 0.3.0 development client with #56. Run `ccp-client admin --version` and `ccp-client admin invitations --help` first. Development builds can report the current stable version. If commands are missing, stop and use the [human setup guides](../../getting-started/README.md). Never automate browser login.

Use a workspace owner or delegated admin key. Issuance requires `invite_read` or `invite_write` for the selected role. Revocation requires `revoke_invitation`.

Use the operator's verified HTTPS origin, instance UUID and pinned CA PEM. Keep the key in an owner-only regular file on Unix. Pass only paths and public identifiers in arguments. Keep secrets out of traces, logs and chat.

```sh
ccp_admin() {
  ccp-client admin --https-origin "$ORIGIN" --instance-id "$INSTANCE" \
    --ca-file "$CA_FILE" --key-file "$KEY_FILE" "$@"
}
```

Require exit zero and JSON `api_version` 1. Read results under `data`. For a workspace, match the operator's UUID in `ccp_admin workspaces`, following `--after` with each non-null `next_cursor`. Verify the name, UUID and archive state with `ccp_admin inspect --workspace-id "$WORKSPACE"`. Stop on ambiguity, a trust or scope mismatch, denied access or an archived workspace. Never silently switch keys or targets.

## Inspect first

Run each read for the same workspace. Follow cursors independently on grants and invitation lists. Distinguish disabled clients and revoked grants from active access.

```sh
ccp_admin grants --workspace-id "$WORKSPACE"
ccp_admin invitations enrollment --workspace-id "$WORKSPACE"
ccp_admin invitations list --workspace-id "$WORKSPACE"
```

## Issue once

Verify that the recipient can reach the advertised HTTPS and mTLS endpoints. For an alternate mTLS origin add the operator-approved `--mtls-origin`. Stop if group enrollment is open. Show the operator the instance, workspace, recipient, role, single use and 30-minute lifetime. Explain that the first individual invitation permanently closes an unused initial group window, even if revoked. Obtain approval before proceeding. Prefer `read`, using `read-write` only when authorized.

Choose a nonexistent `LINK_FILE` in an operator-only directory outside the checkout. Run once on Unix.

```sh
ccp_admin invitations link --workspace-id "$WORKSPACE" --role read --link-out "$LINK_FILE" --confirm
```

Verify the returned workspace and invitation UUID, expiry and one-use cap. Match the UUID in a fresh list and check the role and status. Have the operator privately deliver and then remove the file. Never read it into chat or logs. Omitting export discards the link but still issues an invitation.

## Revoke an unused individual invitation

Match `status.invitation_id` to the approved `INVITATION`. Refresh the list and check individual kind, no target client, zero uses, valid issuer, unexpired and unrevoked state. Present the instance, workspace, invitation ID and effect. Revocation stops future use and leaves existing grants intact. Get confirmation, then run once.

```sh
ccp_admin invitations revoke --workspace-id "$WORKSPACE" --invitation-id "$INVITATION" --confirm
```

Check `completed` and verify `revoked` and `uses` on a fresh list. Redemption can race revocation. Check grants if used. These writes have no revision or replay token. On changed state, a failed export or a lost response, inspect invitations and grants again. A file may be empty or incomplete. Never deliver it, repeat issuance or revoke a guessed match. Ask the operator to resolve any ambiguity.
