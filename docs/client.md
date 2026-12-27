# Client guide

Use the Rust CLI or SDK to enroll with a server and work with shared context.
The client saves credentials locally and sends data operations to the server.

[Documentation index](README.md) · [Server guide](server.md) · [MCP setup](../mcp/README.md)

- [Windows installation](#windows-installation)
  - [Register the workspace bridge on Windows](#register-the-workspace-bridge-on-windows)
  - [Uninstall on Windows](#uninstall-on-windows)
- [Enroll and select a session](#enroll-and-select-a-session)
- [CLI reference](#cli-reference)
- [Entry model](#entry-model)
- [Search and history](#search-and-history)
- [Credentials and permissions](#credentials-and-permissions)
- [Rust SDK](#rust-sdk)
- [Transport and failures](#transport-and-failures)

## Windows installation

Requirements: x86_64 Windows, PowerShell 5.1 or newer, Python 3.10+ available as
`python`, and a recent GitHub CLI (`gh`) with the attestation policy flags described
in [release bundle verification](client-release-bundles.md). Verification requires
GitHub access and any GitHub CLI authentication needed by your environment.
The installer selects the first real Python application on PATH and checks its
minimum version. Microsoft Store aliases under `%LOCALAPPDATA%\Microsoft\WindowsApps`
are ignored; install Python 3.10 or newer if no real interpreter is available.

Check the [release list](https://github.com/Squid-Proxy-Lovers/ccp/releases)
for v0.2.3 before using its installer URL. From a checkout you can also run
`.\install.ps1` to install the current stable assets.

```powershell
irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.3/install.ps1 | iex
```

The versioned URL pins the bootstrap bytes to a release tag, signed and immutable
by project policy. Fetching and running that script trusts GitHub transport and
the repository content at that tag; the bootstrap itself is not
attestation-verified before it runs. The script then authenticates every installed
release component as described below.
Review a replacement release before changing this URL. The v0.2.3 installer
registers the native `ccp` entry by default and supports `-WorkspaceMcp`
and `-Uninstall`.

This selects the latest stable release from the official GitHub repository.
To select the latest published nightly, or pin a dated nightly, invoke the same
script with parameters:

```powershell
$installer = irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.3/install.ps1
& ([scriptblock]::Create($installer)) -Channel nightly
# Pinning also requires -Channel nightly:
# & ([scriptblock]::Create($installer)) -Channel nightly -Version nightly-YYYY-MM-DD-<12-character-SHA>
```

The installer verifies the release manifest's GitHub attestation against the
repository, workflow, source ref and commit, signer commit, and hosted-runner
policy. It checks the Windows executable, matching MCP archive and build metadata
against the signed manifest's sizes and SHA-256 hashes before installing anything.
Missing assets, unavailable verification tools, and verification failures stop
installation. There is no unverified fallback. Older releases without Windows
assets and the signed manifest cannot be installed this way.

The release manifest registers `windows-x86_64` as client-only, mapped to
`ccp-client-windows-x86_64.exe`. Packaging includes its checksum and authenticated
manifest record in stable and nightly releases; no Windows server is distributed.

Installation stages the executable beside its destination and renames it into
`%LOCALAPPDATA%\ccp\bin\ccp-client.exe`. An available `ccp.exe` name is installed as
well; an existing unrelated `ccp` command is retained. `-InstallDir` overrides the
binary directory within `%USERPROFILE%`. The installer rejects reparse points
(including junctions) in every component from that profile down to its install,
MCP and configuration paths. Downloads and publication use private staging
directories created with a protected ACL granting only the current user full
control; their owner and ACL are checked again immediately before publication.
The directory is added to the user PATH. Open a new terminal
after installation; re-run the same installer command to update. Close running
CCP processes before updating if Windows reports a file in use.

Each upgrade builds a fresh MCP venv under `%USERPROFILE%\.ccp-mcp\generations`,
using `Scripts\python.exe`. It validates the package version, import and console
entry point before replacing any installed commands. The generation also retains
its verified matching client. Generation paths stay fixed because venv launchers
contain absolute interpreter paths. The current generation and one previous
installer-recorded generation are kept. Unregistered directories are never pruned.
Close CCP processes before upgrading and restart MCP hosts afterward.

The installer adds CCP to detected Claude, Codex and Cursor configurations, and
refreshes entries it previously configured to use the new matched generation.
Customized entries are retained with a reminder to check their paths. Missing
hosts are reported. Codex configuration requires `codex` on PATH with
`codex mcp add`, `codex mcp get --json` and `codex mcp list --json`.
Unrelated JSON settings remain intact. Before modifying an existing JSON
or Codex config, the installer saves a timestamped
`.backup.*` copy beside it and retains the three most recent installer-recorded
backups per config. Modified or unregistered backups are left alone. Codex edits
use a private staged `CODEX_HOME`.

An ownership record, `.ccp-install.json`, beside the binaries tracks the installer's
alias and active MCP generation. The installer stages both executables and keeps
a private upgrade journal (`.ccp-upgrade.json`) with their previous bytes and the
host configurations. A failed upgrade restores the previous pair and configurations;
a failed candidate build never changes them. If an open process prevents rollback,
the installer exits nonzero and clearly
reports that it is mid-recovery. Close that process and re-run the same command:
recovery and pending cleanup finish before tool checks, downloads or another
upgrade. Keep recovery files until that run succeeds. An unrelated `ccp.exe` is never adopted just because
its name matches. Cleanup checkpoints tolerate already-deleted files and
directories. Recovery checks destination hashes before restoring bytes; an unrelated replacement
`ccp.exe` is kept with a warning and its alias ownership is dropped. Retention
prunes only recorded, identity-checked generations and hash-checked backups,
never an active or rollback generation. Close old MCP hosts if cleanup is blocked
and re-run the command to finish pruning.

Client state defaults to `%USERPROFILE%\.ccp-client` when `HOME` is absent. `HOME`
retains precedence when set, and `CCP_CLIENT_HOME` overrides both. Keep credentials
and workspace profiles on NTFS under your private Windows user profile: the
client relies on inherited profile ACLs, which normally exclude other ordinary
users. It does not inspect or repair Windows ACLs. Secure any custom home or
explicit `--profile` directory with equivalent ACLs before use. Unix permission
checks remain unchanged. Profile publication uses same-directory hard links and
requires a filesystem supporting them. Hidden enrollment-link paste uses the
Windows console through `rpassword`.

### Register the workspace bridge on Windows

Use the v0.2.3 script assigned to `$installer` above to add `ccp-workspace`
alongside `ccp` for detected Claude, Cursor and Codex hosts. From a checkout,
you can also run `.\install.ps1 -WorkspaceMcp`.

```powershell
& ([scriptblock]::Create($installer)) -WorkspaceMcp
```

The installer validates the [workspace bridge](workspace-mcp.md) before
publishing the new generation. The entry uses its
`venv\Scripts\ccp-workspace-mcp.exe` and sets `CCP_CLIENT_BIN` to the
same generation's `ccp-client.exe`. The installer sets `CCP_WORKSPACE_CONFIG`
to `workspace-mcp.json` in the client home described above
(`CCP_CLIENT_HOME`, `HOME\.ccp-client` or `%USERPROFILE%\.ccp-client`).
If the home is a relative path such as `C:dir` or `\dir`, the installer
warns and skips new workspace entries. It refreshes already managed entries
using the last recorded path.

The installer never creates or edits `workspace-mcp.json`. If it is missing, the
installer prints its path and the shape to create once `ccp enroll` has printed
`Profile: <path>`. List only the profiles that host may use. Until the file lists
a profile, hosts report that `ccp-workspace` failed to start. If the file exists,
the installer warns when it is a directory, junction or symlink, or when its ACL
lets accounts other than you, SYSTEM and Administrators access it.

Keep using an installer that supports `-WorkspaceMcp` on upgrades. It refreshes
managed entries even if you omit the switch. If the upgrade fails, rollback
restores them along with the other configuration. It keeps custom entries
and only re-adds a deleted workspace entry if you pass `-WorkspaceMcp`.
When no host has a managed workspace entry left, the installer clears its
workspace ownership record.

### Uninstall on Windows

Use the same v0.2.3 installer or run `.\install.ps1 -Uninstall` from the
checkout. If you chose a custom directory, pass the same `-InstallDir`.

```powershell
& ([scriptblock]::Create($installer)) -Uninstall
```

`-Uninstall` accepts only `-InstallDir`. `-Channel`, `-Version` and `-WorkspaceMcp` are
rejected, and so is an empty install directory, a drive root, or your profile folder itself.

Uninstall relies on the ownership record, `.ccp-install.json`. If there is no record
and nothing CCP-named is left (no `ccp-client.exe`, `ccp.exe` or `.ccp-mcp`), it
reports that there is nothing to remove and succeeds. If CCP files remain but the
record is missing, or a record is present but invalid, it removes nothing, prints
what to delete by hand (including checking the `.ccp-stage-*` generations under
`%USERPROFILE%\.ccp-mcp\generations` and deleting only the ones CCP created), and
exits with an error. The record's MCP fields must also be present and match the installer's
generation layout; otherwise it is treated as invalid. The record is read again after
the lock is taken. It removes `ccp-client.exe` and `ccp.exe` only when each file still matches the
hash the installer recorded; a changed file, or an unrelated `ccp.exe`, is kept with a
warning. It removes an MCP generation under `%USERPROFILE%\.ccp-mcp\generations` only
when it is recorded and still has its recorded creation time and marker hash.
Anything else there is kept. A generation that contains your client state or server
data (`CCP_CLIENT_HOME`, `CCP_SERVER_DATA_DIR`, `CCP_SERVER_HOME`, or the default
client home) is kept too. A generation is removed only when its contents match what
the installer creates: at the top level only `venv`, `ccp-client.exe` and
`.ccp-generation.json`, and inside `venv` only the standard `Include`, `Lib`,
`Scripts`, `share`, `pyvenv.cfg` and `.gitignore`. Each must also be the right type: those names must be real directories
or regular files, not junctions, symlinks or other reparse points. Any other entry,
such as an enrollment directory, keeps the whole generation and the record, and the warning
names the entry for manual review. A relative data location is checked against both PowerShell's current location and the process directory, because they can differ; if the PowerShell location cannot be determined, every generation is kept. Every generation is also kept while any of those locations
passes through a junction or symlink, because that cannot be ruled out as inside. Before it deletes a generation it saves the installer's
`deleting` status, so a re-run finishes an interrupted deletion. When all of that succeeds it removes the installer's
metadata files. If anything was kept, the record stays so a re-run repeats the
warning. It holds the installer's lock while it works and never deletes the lock file.

In `.claude.json` and `.cursor\mcp.json`, uninstall removes the `ccp` entry
only when its command and `CCP_CLIENT_BIN` match the record. A managed
`ccp-workspace` entry must also match its recorded command, `CCP_CLIENT_BIN`
and `CCP_WORKSPACE_CONFIG`. It saves a `.backup.*` copy of each file it
changes and leaves the backups for you to delete.

For Codex, follow the printed instructions to remove matching
`[mcp_servers.ccp]` and `[mcp_servers.ccp-workspace]` tables and their
environment tables by hand. Uninstall leaves `config.toml` and
`workspace-mcp.json` untouched. The ownership record cannot show whether
the installer created the install directory or its user PATH entry, so both
are kept. Delete the directory if empty and unused, and remove it from your
user PATH yourself.

Close CCP and MCP processes if Windows reports a file in use, or an interrupted upgrade
is pending (re-run the install command first), then re-run uninstall; it can be
repeated safely. Enrollments, certificates, keys and workspaces are never deleted.
They live in `%USERPROFILE%\.ccp-client`, or in `HOME\.ccp-client` when `HOME` is set,
or in `CCP_CLIENT_HOME` when that is set. Uninstall prints the path and a quoted
`Remove-Item` command to delete them yourself.

## Enroll and select a session

Install the client using the [installation guide](install.md). The
shell installer supports Linux and macOS on x86_64 and ARM64; the
[PowerShell installer](#windows-installation) supports the Windows x86_64 client.
Ask the server operator for a `read` or `read_write` enrollment token. Replace `YOUR_TOKEN` below; this example
uses the local server's enrollment endpoint:

```bash
ccp-client enroll --redeem-url http://127.0.0.1:1337/auth/redeem --token YOUR_TOKEN
ccp-client sessions
```

For a remote server, use the operator's HTTPS or tunneled enrollment URL.
Enrollment creates a private key on your machine, submits a certificate signing
request (CSR), and saves the issued certificate, session metadata, and server CA.
The private key stays on your machine. Tokens can be redeemed repeatedly until
expiry; each redemption creates a distinct client identity.

Use a session name or ID from `sessions` in later commands. If it matches more
than one server, every command taking a session requires `--endpoint`, including
`delete-session`. Copy the exact mTLS `endpoint` value from `ccp-client sessions`
to select a server.

```bash
ccp-client list my-session --endpoint https://team.example:1338
```

The client checks for a single server before considering access. Within that
server it selects the newest compatible enrollment. An unmatched endpoint fails
without falling back to another server.

To forget all matching local credentials on the selected endpoint, use
`ccp-client delete-session my-session --endpoint https://team.example:1338`.
Other servers' credentials and all server data remain intact.
If a server moves to a new URL, its old and new endpoints count separately.
After verifying the new enrollment, you can forget the old one by passing its
exact URL to `delete-session --endpoint`.

For multiple server sessions, enroll separately with each server endpoint. The
[archived HTTP branch](archive-notes.md) used a different subscription workflow.

## CLI reference

Commands below follow `ccp-client`. Replace values in angle brackets when using
the reference. Run `ccp-client COMMAND --help` for arguments and defaults.
The [quick start](../README.md#quick-start) is a complete create/append/search example.

### Read and discover

| Command | Result |
| --- | --- |
| `sessions` | Saved client sessions and access levels |
| `list <session>` | Active entry summaries |
| `get <session> <name> [--shelf <shelf>] [--book <book>]` | One full entry |
| `history <session> <name> [--shelf <shelf>] [--book <book>]` | Append history |
| `search-entries <session> <query>` | Matching entry names, descriptions, labels, and paths |
| `search-shelves <session> <query>` | Matching shelf names and descriptions |
| `search-books <session> <query>` | Matching book names and descriptions |
| `search-context <session> <query>` | Matching text with snippets |
| `search-deleted <session> [<query>]` | Archived deleted entries |
| `brief-me <session>` | Structure, counts, ten recent entries, and frequent labels |
| `get-entry-at <session> <name> --at <timestamp> [--shelf <shelf>] [--book <book>]` | Content reconstructed at a Unix timestamp in seconds |
| `export <session> [--output <file>]` | A JSON droplet; defaults to stdout |

Export selectors and complete examples are in the [droplet guide](droplet-format.md).

### Write and administer

| Command | Effect |
| --- | --- |
| `add-shelf <session> <shelf> <description>` | Create a shelf or update its description |
| `add-book <session> --shelf <shelf> <book> <description>` | Create a book or update its description |
| `add-entry <session> --shelf <shelf> --book <book> <name> <description> [--labels <a,b>] <data>` | Create an entry in an existing shelf and book |
| `append <session> <name> [--shelf <shelf>] [--book <book>] <content>` | Append text and record history |
| `delete <session> <name> [--shelf <shelf>] [--book <book>]` | Archive an entry |
| `delete-shelf <session> <shelf>` | Remove a shelf and its contents |
| `restore <session> <entry-key>` | Restore an archived entry to its original path |
| `import <session> <file> [--policy error\|overwrite\|skip\|merge-history]` | Import a droplet |
| `revoke-cert <session> <client-common-name>` | Revoke a certificate under the caller's access rules |
| `delete-session <session>` | Forget local enrollments |

Use the `entry_key` returned by `search-deleted` when restoring. Restoration fails
if an active entry already occupies that path. Destructive commands and server
lifecycle operations are available through the CLI; the [MCP bridge](../mcp/README.md)
exposes read, search, create, append, and export tools.

## Entry model

```text
Session
  └── Shelf: a topic, such as research or logs
        └── Book: related entries, such as findings or runbooks
              └── Entry
                    ├── context: text content
                    ├── description and labels
                    └── history: append author, time, and reason
```

An entry's identity is `(session, shelf, book, name)`. Names can repeat in different
books. Omitted shelf and book values select `main/default`. Entry responses also
include shelf and book descriptions.

Appends extend content and record history. Deleted entries are archived separately,
so their names can be reused for new active entries. Imports can replace content
when the operator selects the `overwrite` policy.

## Search and history

`search-entries` matches names, descriptions, labels, shelves, and books and returns
summaries. `search-context` matches entry text and returns snippets. `search-deleted`
queries the archive; omit its query to list deleted entries.

`history` returns append records with `operation_id`, `client_common_name`,
`created_at`, and optional agent, host, and reason metadata. To attribute an append:

```bash
CCP_AGENT_NAME=reviewer CCP_AGENT_HOST=workstation CCP_APPEND_REASON=follow-up \
  ccp-client append my-session day1 --shelf notes --book findings "Additional finding"
```

Agent and host names are supplied labels. The client certificate authenticates
the caller. The [tool-call reference](tool-call-api.md#get_entry_at) describes
point-in-time reads and their reconstruction limits.

## Credentials and permissions

### Local storage model

Credentials live under `~/.ccp-client/enrollments/`. Set `CCP_CLIENT_HOME` to use
another client home. Each `<session-name>--<access>--<client-cn>` directory contains:

| File | Contents |
| --- | --- |
| `metadata.json` | Session name/ID/description, owner, labels, visibility, purpose, access, client CN, mTLS endpoint, certificate expiry, and enrollment time |
| `ca.pem` | Server CA certificate |
| `client.pem` | Issued client certificate |
| `client.key` | Locally generated private key |
| `identity.pem` | Client certificate and private key for TLS |

The client refuses to overwrite an existing enrollment directory. Protect
private-key files and backups. Entries and append history live on the server.

### Session resolution

| Access | Allowed operations |
| --- | --- |
| `read` | Read, list, search, history, briefing, and export |
| `read_write` | Read operations plus create, append, delete, restore, import, and self-revocation |
| `admin` | Write operations plus revocation of other client certificates |

Read-only clients need an administrator to revoke their certificates. The server
checks session scope, access, and revocation on requests.

### Certificate lifetime

Client certificates default to ten years. Expired certificates fail authentication;
ask for a new enrollment token. `CCP_CERT_WARNING_WINDOW_SECONDS` enables advance
expiry warnings; it defaults to zero. Automatic renewal is currently unavailable.
The [server guide](server.md#certificate-lifecycle) covers issuer configuration.

## Rust SDK

The [client crate](../crates/client/README.md) also builds as a library. It uses the
same saved enrollments and `CCP_CLIENT_HOME` as the CLI. To choose a server, pass
the selector and the exact endpoint from `client.sessions()?` to `session_at`,
`writable_session_at` or `delete_session_at`. The following example assumes a
unique server for `my-session`.

```rust
use client::{AddBookRequest, AddEntryRequest, AddShelfRequest, CcpClient};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let client = CcpClient::new();
    let session = client.writable_session("my-session")?;

    session
        .add_shelf(AddShelfRequest {
            shelf_name: "engineering".to_string(),
            shelf_description: "Platform engineering notes".to_string(),
        })
        .await?;
    session
        .add_book(AddBookRequest {
            shelf_name: "engineering".to_string(),
            book_name: "runbooks".to_string(),
            book_description: "Operational references".to_string(),
        })
        .await?;
    let entry = session
        .add_entry(AddEntryRequest {
            shelf_name: "engineering".to_string(),
            book_name: "runbooks".to_string(),
            entry_name: "build-notes".to_string(),
            entry_description: "Local SDK example".to_string(),
            entry_labels: vec!["rust".to_string()],
            entry_data: "typed client call".to_string(),
        })
        .await?;
    println!("created {}", entry.name);
    Ok(())
}
```

## Transport and failures

The client uses persistent TLS connections, a four-byte big-endian frame length,
and Bincode-encoded request/response types from the [protocol crate](../crates/protocol/README.md).
It verifies the server's certificate chain against the enrolled CA and its name
against the enrolled endpoint. The server verifies client certificates and grants.

Calls can fail because an enrollment is missing, a token or certificate is invalid,
a TLS handshake or frame fails, or the server rejects an operation. Keep the
server's returned error when diagnosing a failure. Enrollment files use ordinary
filesystem storage; CLI interaction is driven by arguments.
