# recall-reflect

Recall Reflect helps your coding agent find recurring problems and useful practices across sessions.
It consumes Recall through CLI JSON and JSONL output.
It does not read the Recall database or use Recall Rust internals.

When you omit `--project`, `--repo`, and `--personal`, Reflect uses the current Git repository root.
Outside a Git worktree, Reflect uses personal reflection over the recent `30d` window.
Use `--personal` to select personal reflection inside a repository.

## Install the Reflect skill

Run `recall reflect --help`. If the commands include `skill`, the extension contains the installer.
The published 0.2.1 binary lacks this command. For a local build, follow the build instructions below.

```sh
recall reflect skill install
```

Select the scope and agent in your terminal. For a script, specify both options.
For example, preview the Codex installation for your user account, then install the skill.

```sh
recall reflect skill install --scope user --agent codex --dry-run
recall reflect skill install --scope user --agent codex --yes
```

For one project, run the command from its root with `--scope project` instead.
If the installer reports a conflict, review the existing directory before you retry.
Keep custom instructions outside the managed directory. To update the skill after an extension upgrade, repeat the installation.

Start a new chat in the selected scope. Ask your agent to run a review.

> Use $reflect to review my last 30 days across all projects. What is the most useful change I can make?

The agent uses the local Recall index. It can send excerpts to its model provider.
The review includes evidence and limits for each finding.

## Find recurring signals

By default, Reflect prints a timeline. If `recall reflect --help` lists `--leads`, you can also scan full messages for repeated error codes, connection problems, retries and user follow-ups.

```sh
recall reflect --personal --time 30d --leads
recall reflect --repo owner/repo --time 30d --leads --format json
```

The text view shows up to 20 groups, with error codes first. JSON returns all groups. Each group needs at least two distinct session IDs. Reflect groups user follow-ups across the selected scope. It groups other signals by repository, falling back to the session directory. Directory numbers apply only to this report. The scan skips known subagents, some automated openers and records without a project.

Use the session ID and sequence number in `evidence` to check each match. Look in `contrasts` for possible counterexamples. Both lists keep the earliest match per session. English and Chinese phrase matching can miss incidents or pick up discussion of a test. Several sessions can describe one task.

## Build and use

Install Rust and a compatible Recall binary first.
The extension manifest declares the minimum Recall version.
Run these commands from this repository:

```sh
cargo build --locked --release
./target/release/recall-reflect --recall-extension-manifest
./target/release/recall-reflect --project /absolute/project/path --format json
```

To install the [Reflect skill](skills/reflect/SKILL.md) from this build, run `./target/release/recall-reflect skill install`.
Rebuild the binary after you edit the skill.

Set `RECALL_BIN` to select a Recall binary outside `PATH`.
Use `cargo test --locked` to run the unit tests and CLI integration tests.

## Releases

The package version in `Cargo.toml` is the release version source.
After the local gates and CI pass, an authorized release owner pushes the matching `v<version>` tag.
For example, version `0.2.2` uses tag `v0.2.2`.
Use `-alpha.N`, `-beta.N`, or `-rc.N` for prereleases.

The release workflow validates the tag, package, and extension manifest before building four platform archives.
It publishes `recall-reflect-v<version>-<target>.tar.gz` on Unix and `.zip` on Windows, with `checksums.txt`.
The `catalog-sync.yml` workflow in [`recall-org/extensions`](https://github.com/recall-org/extensions) updates the extension catalog separately.
