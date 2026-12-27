---
name: ccp-shelves
description: Inspect the state of a specific CCP shelf and archive or restore it after operator confirmation.
metadata:
  version: "1.0.0"
---

# Archive or restore one shelf

Minimum CLI is the 0.3.0 development client with #56. Run `ccp-client admin --version` and `ccp-client admin shelves --help` first. Development builds can report the current stable version. If commands are missing, stop and use the [human setup guides](../../getting-started/README.md). Never automate browser login.

Use a workspace owner or delegated admin key with workspace read access and the corresponding `archive_shelf` or `restore_shelf` permission.

Use the operator's verified HTTPS origin, instance UUID and pinned CA PEM. Keep the key in an owner-only regular file on Unix. Pass only paths and public identifiers in arguments. Keep secrets out of traces, logs and chat.

```sh
ccp_admin() {
  ccp-client admin --https-origin "$ORIGIN" --instance-id "$INSTANCE" \
    --ca-file "$CA_FILE" --key-file "$KEY_FILE" "$@"
}
```

Require exit zero and JSON `api_version` 1. Read results under `data`. For a workspace, match the operator's UUID in `ccp_admin workspaces`, following `--after` with each non-null `next_cursor`. Verify the name, UUID and archive state with `ccp_admin inspect --workspace-id "$WORKSPACE"`. Stop on ambiguity, a trust or scope mismatch, denied access or an archived workspace. Never silently switch keys or targets.

## Identify the shelf

Use the operator's explicit shelf UUID from the panel. Never infer the target from a partial name or the first matching shelf. Read its state.

```sh
ccp_admin shelves state --workspace-id "$WORKSPACE" --shelf-id "$SHELF"
```

Match both IDs and record `revision` as `REV` and the current `archived` flag. If already in the desired state, report it and stop. Show the instance, workspace, shelf UUID, revision and intended direction. Archiving hides the shelf and blocks normal reads and new changes beneath it. Restoring makes it visible again and preserves individual entry archive flags.

## Confirm and verify

Obtain explicit confirmation for that shelf and direction. Generate a fresh UUID `OP` and keep it with the request. Run only the approved transition.

```sh
ccp_admin shelves archive --workspace-id "$WORKSPACE" --shelf-id "$SHELF" --expected-revision "$REV" --operation-id "$OP" --confirm
```

For an approved restore, use the revision of the archived shelf.

```sh
ccp_admin shelves restore --workspace-id "$WORKSPACE" --shelf-id "$SHELF" --expected-revision "$REV" --operation-id "$OP" --confirm
```

Check `operation_id` and both IDs, the requested flag and the next revision inside `result`. Always repeat the state read because a receipt can be historical. Confirm the live flag and revision. On stale revision, reread and reconfirm before considering another change. On a lost response or mismatched result, inspect current state and report uncertainty. Never silently replay the write, reverse it, or substitute a new revision or operation ID.
