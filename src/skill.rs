use std::io::IsTerminal;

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
        let workflow = kitup::run_bundled_skill_install(&kitup::InstallWorkflowOptions {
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
        })?;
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
            println!("{}", INSTALL_UX.canceled);
        } else {
            for skipped in &workflow.report.skipped {
                println!(
                    "Reflect is already installed in {}.",
                    skipped.target.target_dir.display()
                );
            }
            if !dry_run {
                println!(
                    "Start a new chat and ask your agent to use $reflect to review your last 30 days across all projects."
                );
            }
        }
        Ok(())
    }
}

fn bundle() -> kitup::SkillBundle {
    kitup::files_bundle(vec![
        kitup::SkillFile {
            path: "SKILL.md".into(),
            contents: include_bytes!("../skills/reflect/SKILL.md").to_vec(),
            mode: None,
        },
        kitup::SkillFile {
            path: "agents/openai.yaml".into(),
            contents: include_bytes!("../skills/reflect/agents/openai.yaml").to_vec(),
            mode: None,
        },
    ])
}
