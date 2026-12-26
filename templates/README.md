# Workspace templates

A template gives your workspace a shelf, books and starter entries.

**During setup**, choose a built-in or start empty. Previewing a template on
your server creates nothing. Creating the workspace saves the selected layout
and your first owner account together. Keep secrets out of template fields.

**For an existing workspace**, use the CLI or MCP. A dry run previews the
layout offline. Applying it requires a read/write profile. In **Settings →
Shelf and book creation**, the owner can restrict either action independently.
Check that your profile can create any missing shelves and books before applying.

Guidance stays in a **Guidance draft** entry for a workspace owner to review and publish
separately. Applying a template never updates a guidance board.

| Built-in | When to use it | Variables |
| --- | --- | --- |
| [`hill-climbing`](builtins/hill-climbing.json) | Compare repeated experiments against one metric, record failures and maintain a leaderboard | `objective` required. Optional `eval_command`, `noise_floor`, `runs` and `constraints` |
| [`code-review`](builtins/code-review.json) | Divide a review by dimension and verify findings in a shared report | `scope` defaults to `current changes` |
| [`research-handoff`](builtins/research-handoff.json) | Track sources, findings, assumptions and open questions across sessions | `topic` defaults to `investigation` |

## CLI

Use your client executable for `ccp-client` below (`client` from a source build).
Set `WORKSPACE_ID` to a canonical, non-nil workspace UUID and `PROFILE` to your
enrolled profile directory. All three commands return JSON.

```bash
ccp-client workspace template list
ccp-client workspace template show hill-climbing
ccp-client workspace template apply hill-climbing --workspace "$WORKSPACE_ID" \
  --var 'objective=lower p95 latency' --var 'eval_command=make bench' \
  --var 'noise_floor=3 ms' --dry-run
```

Review the plan first. For a write, supply the same inputs and an explicit profile.

```bash
ccp-client workspace template apply hill-climbing --workspace "$WORKSPACE_ID" \
  --var 'objective=lower p95 latency' --var 'eval_command=make bench' \
  --var 'noise_floor=3 ms' --profile "$PROFILE"
```

To customize a built-in, save its `show` output to a new JSON file, edit it,
then pass `--file` in place of the name. Use `--shelf-name` to keep a separate
copy of any single-shelf layout. The override is literal.

```bash
ccp-client workspace template show code-review > review.json
ccp-client workspace template apply --file review.json --workspace "$WORKSPACE_ID" \
  --var 'scope=release candidate' --shelf-name 'Review 2' --dry-run
```

List, show and dry run work offline. A preview renders the complete intended
layout without opening a profile, checking permissions or reading current
workspace contents. It includes label suggestions and the draft in its target
book. Variable values may appear in the command line, preview and shared
workspace. Keep secrets out of templates and inputs.

## Manifest schema, version 1

Use a UTF-8 JSON object with the fields below. Unknown fields are rejected.
Configure your editor with the [version 1 JSON Schema](manifest-v1.schema.json)
to check the structure. Run a preview to check substitutions, byte limits and
name collisions. This example includes a variable, entry label and board draft.

```json
{
  "name": "weekly-notes",
  "version": 1,
  "description": "Collect decisions for {{team}}.",
  "variables": [{"name": "team", "default": "Platform"}],
  "labels": ["state:open", "state:resolved"],
  "shelves": [{
    "name": "{{team}} notes",
    "books": [{
      "name": "decisions",
      "seed_entries": [{
        "name": "First meeting",
        "description": "Agenda for {{team}}",
        "text": "Record the decision, owner and follow-up date.",
        "labels": ["state:open"]
      }]
    }]
  }],
  "guidance": "Read decisions before the next {{team}} meeting."
}
```

| Object | Required fields | Optional fields |
| --- | --- | --- |
| Manifest | `version` integer 1, `name` string, `description` string, `shelves` nonempty array of shelves | `variables` array of declarations, `labels` string array, `guidance` string |
| Declaration | `name` string of 1 to 64 ASCII letters, digits or underscores | `default` string. Omit to require a value |
| Shelf | `name` string, `books` nonempty array of books | `description` string |
| Book | `name` string | `description` string, `seed_entries` array of seeds |
| Seed | `name` and `text` strings | `description` string, `labels` string array |

Omitted arrays default to empty and optional descriptions to an empty string.
Use `{{key}}` in descriptions, shelf/book/seed names, labels, seed text and
guidance. Each CLI `--var key=value` splits at the first equals sign. Substitution
is literal and single pass. The client never evaluates commands or fetches
resources. Unknown, duplicate, missing or blank variable values fail validation.
Label suggestions describe a vocabulary. Only a seed's own labels are attached.

- Use up to 256 total shelves, books and entries, including the draft. Each input
  file, private MCP request and compact rendered plan is limited to 512 KiB.
- Names allow 256 UTF-8 bytes and descriptions allow 4096. Shelf, book and seed
  names are trimmed and must be unique under their parent after expansion.
  Names and labels must be nonblank and free of control characters.
- Each label array permits 32 distinct strings of up to 128 bytes each.
  Seed text allows 256 KiB. The limits apply to expanded text.
- Optional guidance must be nonblank and fit in 8192 UTF-8 bytes. It adds
  `Guidance draft` to the first shelf's first book. Reserve that entry name
  there when supplying guidance. Omitting guidance skips the draft.

## Results and interrupted runs

A preview returns `workspace_id`, `dry_run: true`, `plan` and a `guidance` notice
or null. A completed write returns `workspace_id`, `dry_run: false`, `name`,
`version`, `labels`, the notice and ordered `steps`. Each step gives `kind`,
`name`, `id`, `parent_id` and `outcome`.

| Outcome | Meaning |
| --- | --- |
| `created` | The item was missing and the client created it. |
| `reused` | The active item already matched, including its description and any seed text and ordered labels. |
| `preserved` | The exact name exists with different content or metadata. The client left it unchanged. Review any preserved draft before publishing. |
| `resumed` | The client finished the saved operation for this seed. |

Apply is incremental. A timeout, interruption or concurrent create can leave a
partial layout. Inspect the workspace and repeat the identical request on the
same profile. The client checks paginated active listings by exact case-sensitive
name within the explicit workspace, shelf or book. It never revises, restores or
deletes entries. An archived item does not occupy an active name.

Each shelf or book creation is attempted once per invocation. A seed's operation
UUID is bound to the client, workspace, rendered plan, book, seed and previous
terminal entry operation. The profile saves the original request before sending
it. On interruption the same plan finishes the pending intent even if the server
already lists the seed. Changed inputs or unrelated pending operations cannot
replay it. Inspect pending metadata with `ccp-client workspace content --profile
"$PROFILE" pending`. If the original credentials or target are no longer usable,
follow the [entry recovery procedure](../docs/workspace-content-mutations.md).

## Workspace MCP

The local bridge uses the same client and built-ins. The JSON examples below
are tool arguments. A write needs an explicit workspace UUID even when a
selection handle has a default.

### `workspace_templates`

Omit arguments to receive a `templates` array of names, versions, descriptions
and variable declarations. Supply the optional string `name` for one complete
manifest. Discovery requires no profile.

```json
{}
```

```json
{"name": "research-handoff"}
```

### `workspace_apply_template`

Required fields are `profile` (configured alias string) and `request` (object).
The request requires `workspace_id` (UUID string) and exactly one of `name`
(built-in string) or `manifest` (inline version 1 object). Optional fields are
`variables` (string-to-string object), `shelf_name` (string) and `dry_run`
(boolean, default false). The bridge stages the request in a temporary private
file. It accepts no caller-supplied file paths.

Preview a built-in using a configured alias.

```json
{
  "profile": "office",
  "request": {
    "workspace_id": "e731c2f1-5e7a-432b-876d-d2c83c62f623",
    "name": "hill-climbing",
    "variables": {"objective": "lower p95 latency", "runs": "5"},
    "shelf_name": "Latency trials",
    "dry_run": true
  }
}
```

Apply an inline manifest after reviewing its preview. Reuse the same request
to resume. Successful writes also receive the usual live guidance context.
Discovery and previews skip that read.

```json
{
  "profile": "office",
  "request": {
    "workspace_id": "e731c2f1-5e7a-432b-876d-d2c83c62f623",
    "manifest": {
      "name": "weekly-notes",
      "version": 1,
      "description": "Collect weekly decisions.",
      "shelves": [{"name": "Team notes", "books": [{"name": "decisions"}]}],
      "guidance": "Review decisions at the next meeting."
    },
    "dry_run": false
  }
}
```
