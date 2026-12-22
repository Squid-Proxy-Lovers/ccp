# Install CCP administration skills

Start with the [human setup guides](../getting-started/README.md). Each directory is an independent versioned skill. Choose only the workflows the operator needs.

- [`ccp-local-instance`](ccp-local-instance/SKILL.md) starts or reopens the local panel.
- [`ccp-workspace-access`](ccp-workspace-access/SKILL.md) inspects access and manages individual invitations.
- [`ccp-guidance`](ccp-guidance/SKILL.md) reads and publishes guidance.
- [`ccp-shelves`](ccp-shelves/SKILL.md) archives and restores shelves.

From the repository root, choose one directory and copy it to a new folder in the agent's skill directory. For example, on Unix with a host that discovers `~/.agents/skills`, run the following once for each selected name. The second mkdir refuses to replace an existing installation.

```sh
name=ccp-guidance
dest="$HOME/.agents/skills"
mkdir -p "$dest" &&
  mkdir "$dest/$name" &&
  cp "skills/$name/SKILL.md" "$dest/$name/"
```

Reload skills in the host and check that the selected name and description appear. To update, compare the version in the source and installed frontmatter and review changes before replacing that file. The setup links inside each skill refer to this source tree. Keep a link to the matching checkout for the operator.

Install CCP separately. The local skill needs the server with browser setup. The other skills require the client with #56 and the corresponding workspace v1 server routes. The 0.3.0 development builds can still print 0.2.2, so verify each required subcommand with `--help`. No MCP server or workspace profile is needed. Keep all keys and generated links outside the skill tree.

## Trusted inputs

Obtain the admin HTTPS origin, instance UUID and CA PEM from the operator through a trusted channel. On a **stopped** local instance, `ccp-server workspace-tls-info --data-dir "$DATA"` returns JSON with `instance_id`, `ca_certificate_pem` and `ca_sha256`. Save just the decoded PEM to the CA file, check the fingerprint against the server console and protect that file from changes. Never copy the private TLS bundle.

The examples use a 0600 regular key file on Unix. For a secret provider, replace `--key-file "$KEY_FILE"` with `--key-stdin` and pipe one key directly from the provider for each call. Interactive stdin is refused. Private file input and link export require Unix. Never put secret values in arguments, shell variables, command traces, transcripts or browser automation.
