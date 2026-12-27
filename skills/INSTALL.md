# Install CCP administration skills

Start with the [human setup guides](../getting-started/README.md). Each directory is an independent versioned skill. Choose only the workflows the operator needs.

- [`ccp-local-instance`](ccp-local-instance/SKILL.md) starts or reopens the local panel.
- [`ccp-workspace-access`](ccp-workspace-access/SKILL.md) inspects access and manages individual invitations.
- [`ccp-guidance`](ccp-guidance/SKILL.md) reads and publishes guidance.
- [`ccp-shelves`](ccp-shelves/SKILL.md) archives and restores shelves.

From a checkout you intend to keep, choose one skill at a time. This example uses Python 3 on Unix and a host that discovers `~/.agents/skills`. It keeps the guide link pointed at the matching checkout and refuses to overwrite an installed skill.

```sh
name=ccp-guidance
dest="$HOME/.agents/skills"
python3 -I - "$name" "$dest" <<'PY'
from pathlib import Path
import sys

name, destination = sys.argv[1:]
source = Path("skills") / name / "SKILL.md"
guide = Path("getting-started/README.md").resolve(strict=True).as_uri()
text = source.read_text().replace("../../getting-started/README.md", guide)
target = Path(destination) / name
target.mkdir(parents=True, exist_ok=False)
(target / "SKILL.md").write_text(text)
PY
```

Reload skills in the host and check that the selected name and description appear. To update, compare the version in the source and installed frontmatter and review changes before replacing that file. Reinstall the skill if you move the source checkout.

Install CCP separately. The examples use `ccp-client` because another program may already own `ccp`. For source builds, use the verified client binary path. The local skill needs the server with browser setup. The other skills require the client with #56 and the corresponding workspace v1 server routes. Development builds can report the current stable version. Verify each required subcommand with `--help`. No MCP server or workspace profile is needed. Keep all keys and generated links outside the skill tree.

## Trusted inputs

Obtain the admin HTTPS origin, instance UUID and CA PEM from the operator through a trusted channel. On a **stopped** local instance, `ccp-server workspace-tls-info --data-dir "$DATA"` returns JSON with `instance_id`, `ca_certificate_pem` and `ca_sha256`. Save just the decoded PEM to the CA file, check the fingerprint against the server console and protect that file from changes. Never copy the private TLS bundle.

The examples use a 0600 regular key file on Unix. For a secret provider, replace `--key-file "$KEY_FILE"` with `--key-stdin` and pipe one key directly from the provider for each call. Interactive stdin is refused. Private file input and link export require Unix. Never put secret values in arguments, shell variables, command traces, transcripts or browser automation.
