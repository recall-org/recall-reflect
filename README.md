# recall-reflect

Official Recall extension for timeline-first workflow reflection.
It consumes Recall through CLI JSON and JSONL output.
It does not read the Recall database or use Recall Rust internals.

When you omit `--project`, `--repo`, and `--personal`, Reflect uses the current Git repository root.
Outside a Git worktree, Reflect uses personal reflection over the recent `30d` window.
Use `--personal` to select personal reflection inside a repository.

## Build and use

Install Rust and a compatible Recall binary first.
The extension manifest declares the minimum Recall version.
Run these commands from this repository:

```sh
cargo build --locked --release
./target/release/recall-reflect --recall-extension-manifest
./target/release/recall-reflect --project /absolute/project/path --format json
```

Set `RECALL_BIN` to select a Recall binary outside `PATH`.
Use `cargo test --locked` to run the unit tests and CLI integration tests.
The discussion workflow lives in [`skills/reflect/SKILL.md`](skills/reflect/SKILL.md).

## Releases

The package version in `Cargo.toml` is the release version source.
After the local gates and CI pass, an authorized release owner pushes the matching `v<version>` tag.
For example, version `0.2.2` uses tag `v0.2.2`.
Use `-alpha.N`, `-beta.N`, or `-rc.N` for prereleases.

The release workflow validates the tag, package, and extension manifest before building four platform archives.
It publishes `recall-reflect-v<version>-<target>.tar.gz` on Unix and `.zip` on Windows, with `checksums.txt`.
The `catalog-sync.yml` workflow in [`recall-org/extensions`](https://github.com/recall-org/extensions) updates the extension catalog separately.
