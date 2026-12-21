# Security

The default automation service reads line-delimited JSON from its parent's
stdin and writes only responses to stdout. It opens no network port and runs no
Python or shell source inside Rust. The Python client starts a dedicated local
headless process.

The native editor has a separate, opt-in bridge enabled only by
`--agent-bridge <descriptor.json>`. It binds a random TCP port on
`127.0.0.1`, requires a fresh random token from the atomically published
descriptor, caps clients/queue/packet size, and removes the matching descriptor
on clean exit. It is a local trusted-agent interface, not a remote or sandboxed
service. Keep the descriptor private, outside version control, and use a new
path after an unclean crash once the editor process is confirmed stopped. Do not
forward the loopback port or put the descriptor in a shared directory.

Project paths supplied to save/open are local file operations. Use the service
only with scripts and hosts you choose to run. There is no sandbox, remote
authentication, plug-in loader, or automatic code execution in project files.

For a suspected vulnerability, send details privately to the repository owner
before publishing a reproducer that exposes user data. A public disclosure
contact will be added before the first public release.

The local-first crash and diagnostic boundary is recorded in
[decision 0051](docs/decisions/0051-local-crash-and-log-redaction.md). Reports
must be inspected for paths, project content, and bridge credentials before
sharing. The optional [support summary](docs/SUPPORT_POLICY.md) omits paths and user strings by construction. Raw logs and other attachments are not scrubbed. There are no automatic crash uploads.
