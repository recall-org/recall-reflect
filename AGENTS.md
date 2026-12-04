# Recall Reflect

Recall Reflect analyzes session timelines through the Recall CLI JSON and JSONL protocol.
Keep the extension independent of the Recall database and Rust internals.
Use `skills/reflect/SKILL.md` for the discussion workflow.

## Development

Keep the package version in `Cargo.toml` as the release version source.
Keep `Cargo.lock` committed and use locked dependency builds.
Do not add code comments or documentation comments.
Preserve machine-readable stdout and send diagnostics to stderr.

Before pushing, run these commands:

```sh
cargo audit --file Cargo.lock
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo run --locked -- --recall-extension-manifest
cargo run --locked -- --help
```

The manifest must report `name: reflect`, protocol `2`, a valid minimum Recall version, and the package version.
Run the binary through the affected CLI entrypoint before reporting a behavior change as complete.
Use an isolated Recall installation for probes that write index data.

## Releases

Use `v<version>` tags with SemVer versions.
Use only `-alpha.N`, `-beta.N`, or `-rc.N` for prereleases.
The release workflow validates the tag and manifest before building four platform archives.
It publishes assets and checksums with this repository's `GITHUB_TOKEN`.
The `catalog-sync.yml` workflow in `recall-org/extensions` updates the catalog separately.
Do not add credentials that can write to another repository.
Do not move or reuse a published tag.
