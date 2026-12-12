# ebxr

Query Suricata rules from [EveBox Rules](https://rules.evebox.org) in a terminal.

## Install

On x86-64 or ARM64 Linux, install or update to the latest stable release with

```sh
curl -fsSL https://github.com/EveBox/ebxr/releases/latest/download/install.sh | bash
```

The [installer](install.sh) selects the archive for your architecture, checks
its SHA-256 digest against the release's `SHA256SUMS` and installs `ebxr` in
`~/.local/bin`. It runs without sudo and leaves your shell profile unchanged.
If needed, add `export PATH="$HOME/.local/bin:$PATH"` to your shell profile.

### Manual installation

Download the archive for your architecture and `SHA256SUMS` from
[GitHub Releases](https://github.com/EveBox/ebxr/releases). From the download
directory, verify and install the binary with

```sh
archive="ebxr-$(uname -m)-unknown-linux-musl.tar.gz"
grep -F "  $archive" SHA256SUMS | sha256sum --check &&
  tar -xzf "$archive" ebxr &&
  install -Dm755 ebxr "$HOME/.local/bin/ebxr"
```

### From source

With stable Rust and a C compiler installed, you can install the latest code
from the default branch directly from GitHub:

```sh
cargo install --git https://github.com/EveBox/ebxr.git --locked
```

Or, from the root of a local checkout, run

```sh
cargo install --locked --path .
```

Cargo normally installs the executable in `~/.cargo/bin`.

## Get started

[Create an API key](https://rules.evebox.org/app/profile#api-keys) in your profile.
Copy it when it's shown, then paste it at the hidden prompt.

```sh
ebxr login
ebxr q Go-http-client
```

For a shell or CI job, you can set `EVEBOX_RULES_API_KEY` from your secret manager
and skip login. The environment variable takes precedence over the saved key.
Queries use the same ruleset access as the key's owner.

`login` checks the key's format locally. The API verifies the key on your first
query. The key is stored in plain text in `ebxr/api-key` under your user
configuration directory, with owner-only permissions on Unix. On Linux this
defaults to `~/.config/ebxr/api-key` and respects `XDG_CONFIG_HOME`. Run
`ebxr login` again to replace the key. Delete the file to forget it locally,
or revoke the key in your web profile.

## Query

```sh
ebxr q ET USER_AGENTS --limit 5
ebxr q ET USER_AGENTS --limit 5 --offset 5
ebxr q dns --limit 1000 --exclude-source et/open --exclude-source local
ebxr q Go-http-client --json | jq -r '.rules[] | [.source, .sid, .msg] | @tsv'
```

Every term must match somewhere in the rule text. Matching is case-insensitive.
The API accepts up to eight terms and treats `%` and `_` as wildcards.
Results are newest first. `--limit` defaults to 100 matches and accepts 1 to
1,000. For larger queries, `ebxr` fetches up to 100 matches per request, one
request at a time.

`ebxr q` prints one full rule per line. When multiple sources include the exact
same rule text, only the first match across all fetched pages is shown.
Disabled rules start with `#`. Rules with the same SID but different text
remain distinct.
`--limit` and `--offset` apply before duplicates are removed. Paging hints and
errors go to standard error.

Use `--json` for the complete [API response](https://rules.evebox.org/api/v1),
including every source's copy of each rule, URLs and pagination. Multiple pages
are combined into one JSON object with the original offset, combined count
and the next offset from the last page.

Rules and JSON are syntax highlighted in color terminals. Pipes and redirected
files receive plain output. Set `NO_COLOR=1` to disable highlighting.

## Static Linux build

On x86-64 Linux, install a musl C compiler (for example, `musl-tools` on Debian)
and run

```sh
rustup target add x86_64-unknown-linux-musl
cargo static
target/x86_64-unknown-linux-musl/release/ebxr --version
```

The resulting executable is self-contained. HTTPS uses rustls with bundled
WebPKI roots. The `cargo static` alias is defined in `.cargo/config.toml`.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The tests run without a live API key or a network connection.

## Releases

[CI](.github/workflows/ci.yml) builds and tests static Linux binaries for
x86-64 and ARM64 on pull requests, pushes to `main` and version tags.
To release, update the package version in `Cargo.toml` and `Cargo.lock`,
commit the changes and push an annotated tag matching the version without a
`v` prefix. For example, for version 0.1.0 run

```sh
git tag -a 0.1.0 -m "ebxr 0.1.0"
git push origin 0.1.0
```

After both builds pass, GitHub Actions publishes a release with generated
notes, `install.sh`, both archives and `SHA256SUMS`. A tag such as `0.1.0-rc.1` publishes
a prerelease. Branch and pull request builds only upload workflow artifacts.

## License

You may use `ebxr` under either the [MIT License](LICENSE-MIT) or the
[Apache License, Version 2.0](LICENSE-APACHE), at your option.
