use std::io::{self, IsTerminal, Write};
use std::path::Path;

use anyhow::Result;
use clap::Subcommand;
use kitup::INSTALL_UX;

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Manage the Reflect agent skill", subcommand)]
    Skill(Skill),
}

#[derive(Subcommand)]
pub enum Skill {
    #[command(about = "Install the bundled Reflect skill for your coding agent")]
    Install {
        #[arg(long, value_parser = ["user", "project"], help = INSTALL_UX.scope_flag)]
        scope: Option<String>,
        #[arg(long = "agent", help = INSTALL_UX.agent_flag)]
        agents: Vec<String>,
        #[arg(long, help = INSTALL_UX.dry_run_flag)]
        dry_run: bool,
        #[arg(short, long, help = INSTALL_UX.yes_flag)]
        yes: bool,
    },
}

impl Command {
    pub fn run(self) -> Result<()> {
        let Self::Skill(Skill::Install { scope, agents, dry_run, yes }) = self;
        let flags = kitup::parse_install_flags(kitup::InstallFlagValues {
            scope,
            agents,
            ..Default::default()
        });
        kitup::install_flag_error(&flags.errors)?;
        let options = kitup::InstallWorkflowOptions {
            install: kitup::InstallOptions {
                base: kitup::BaseOptions::default(),
                app_id: "recall-reflect".into(),
                skill_bundle: bundle(),
                scope: flags.scope,
                agents: flags.agents,
                force: false,
            },
            yes,
            dry_run,
            stdin_tty: std::io::stdin().is_terminal(),
            current_agent: None,
            default_scope: Some(kitup::Scope::User),
            scope_set: flags.scope_set,
            prompt_scope: true,
        };
        let mut stdin = io::stdin().lock();
        let workflow = if options.stdin_tty {
            kitup::run_bundled_skill_install_with_io(
                &options,
                &mut stdin,
                &mut io::stderr().lock(),
            )?
        } else {
            let mut output = Vec::new();
            let result =
                kitup::run_bundled_skill_install_with_io(&options, &mut stdin, &mut output)?;
            if kitup::classify_install_workflow_exit(&result).ok {
                io::stdout().write_all(&output)?;
            } else {
                io::stderr().write_all(&output)?;
            }
            result
        };
        for conflict in &workflow.report.conflicts {
            eprintln!(
                "Cannot install Reflect in {} ({}).",
                conflict.target.target_dir.display(),
                conflict.reason
            );
        }
        if !workflow.selection.errors.is_empty() {
            anyhow::bail!(
                "Select a scope and a supported agent. For example, run `recall reflect skill install --scope user --agent codex --dry-run`."
            );
        }
        kitup::install_workflow_error(&workflow)?;
        if workflow.canceled {
            eprintln!("{}", INSTALL_UX.canceled);
            return Ok(());
        }
        let report = workflow.report;
        for skipped in report.skipped {
            verify_bundle(&skipped.target.target_dir)?;
            println!("Reflect is already installed in {}.", skipped.target.target_dir.display());
        }
        if !dry_run {
            for target in report.installed.iter().chain(&report.updated) {
                verify_bundle(&target.target_dir)?;
            }
            println!(
                "Start a new chat and ask your agent to use $reflect to review your last 30 days across all projects."
            );
        }
        Ok(())
    }
}

const FILES: &[(&str, &[u8])] = &[
    ("SKILL.md", include_bytes!("../skills/reflect/SKILL.md")),
    ("agents/openai.yaml", include_bytes!("../skills/reflect/agents/openai.yaml")),
];

fn bundle() -> kitup::SkillBundle {
    kitup::files_bundle(
        FILES
            .iter()
            .map(|(path, contents)| kitup::SkillFile {
                path: (*path).into(),
                contents: contents.to_vec(),
                mode: None,
            })
            .collect(),
    )
}

fn verify_bundle(dir: &Path) -> Result<()> {
    for (name, expected) in FILES {
        let path = dir.join(name);
        let regular = path
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == expected.len() as u64);
        if !regular || !std::fs::read(&path).is_ok_and(|bytes| bytes == *expected) {
            anyhow::bail!(
                "{} is missing or differs from the bundled file. Move {} to a backup location and install the skill again.",
                path.display(),
                dir.display()
            );
        }
    }
    Ok(())
}
