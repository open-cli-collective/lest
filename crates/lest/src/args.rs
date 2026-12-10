use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Run end-to-end flows against real systems, and record demos from them.
#[derive(Debug, Parser)]
#[command(name = "lest", version = lest_core::VERSION, about, long_about = None, propagate_version = true)]
pub struct Cli {
    /// Project directory (default: the nearest ancestor with a lest.yaml).
    #[arg(short = 'p', long, global = true, value_name = "DIR")]
    pub project: Option<PathBuf>,
    /// Disable color.
    #[arg(long, global = true)]
    pub no_color: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run one or more flows.
    Run(RunArgs),
    /// List the project's flows.
    #[command(visible_alias = "ls")]
    List(ListArgs),
    /// Show one flow.
    Get(GetArgs),
    /// Check flow files for errors.
    Validate(ValidateArgs),
    /// Inspect past runs.
    Runs {
        #[command(subcommand)]
        command: RunsCommand,
    },
    /// Run the cleanups a past run recorded but did not run.
    Cleanup(CleanupArgs),
    /// List the flows affected by changes since a git ref.
    Affected(AffectedArgs),
    /// Zip a run's report and artifacts, with a manifest of checksums.
    Bundle(BundleArgs),
    /// Create a lest.yaml and an example flow.
    Init(InitArgs),
    /// Check that tools, browsers and settings are ready.
    Doctor,
    /// Store and remove secrets in the OS keyring.
    Secrets {
        #[command(subcommand)]
        command: SecretsCommand,
    },
    /// Print a JSON Schema.
    Schema {
        #[arg(value_enum, default_value_t = SchemaKind::Flow)]
        kind: SchemaKind,
    },
    /// Open the UI.
    Ui(UiArgs),
    /// Explain why a run's step failed.
    Explain(ExplainArgs),
    /// Print everything needed to pick up a failed run, ready to paste.
    Context(ExplainArgs),
    /// Print documentation.
    Docs {
        #[command(subcommand)]
        command: DocsCommand,
    },
    /// Show or change settings.
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Remove stored run data.
    Data {
        #[command(subcommand)]
        command: DataCommand,
    },
}

#[derive(Debug, Args)]
pub struct RunArgs {
    /// Flow ids, unique id prefixes, or paths to .lest.yaml files.
    pub flows: Vec<String>,
    /// Also run every flow with this tag (repeatable).
    #[arg(short = 't', long = "tag", value_name = "TAG")]
    pub tags: Vec<String>,
    /// Also run the flows affected by changes since this ref (its merge base
    /// with HEAD), as `lest affected` selects them.
    #[arg(long, value_name = "REF")]
    pub affected: Option<String>,
    /// How many flows run at once when several are selected.
    #[arg(long, value_name = "N", default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..))]
    pub max_parallel: u16,
    /// Environment to run against.
    #[arg(short = 'e', long = "env", value_name = "NAME")]
    pub environment: Option<String>,
    /// Input value, repeatable.
    #[arg(short = 'i', long = "input", value_name = "NAME=VALUE")]
    pub inputs: Vec<String>,
    /// Re-run from this top-level step, reusing earlier results from the
    /// latest run (or --resume-run).
    #[arg(long, value_name = "STEP")]
    pub from: Option<String>,
    /// The run to take earlier results from when using --from.
    #[arg(long, value_name = "RUN", requires = "from")]
    pub resume_run: Option<String>,
    /// Write the JSON report to this path; with several flows, a directory
    /// that gets one `<flow>.json` per flow.
    #[arg(short = 'o', long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Write a JUnit XML report to this path; with several flows, one file
    /// with a test suite per flow.
    #[arg(long, value_name = "PATH")]
    pub junit: Option<PathBuf>,
    /// Show the browser window for browser steps.
    #[arg(long)]
    pub headed: bool,
    /// Never start an interactive sign-in for a tool.
    #[arg(long)]
    pub non_interactive: bool,
    /// Print only the final result line.
    #[arg(short = 'q', long)]
    pub quiet: bool,
}

/// A run given by id, or the newest run of a flow.
#[derive(Debug, Args)]
#[group(required = true, multiple = false)]
pub struct RunRef {
    /// Run id or unique prefix.
    pub run: Option<String>,
    /// The newest finished run of this flow instead of a run id.
    #[arg(long, value_name = "FLOW")]
    pub flow: Option<String>,
}

#[derive(Debug, Args)]
pub struct ExplainArgs {
    #[command(flatten)]
    pub run: RunRef,
    /// The step (default: the first failed step).
    #[arg(long)]
    pub step: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum DocsCommand {
    /// The flow authoring guide and references, for coding agents.
    Agent,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print the settings and the AI provider they resolve to.
    Show,
    /// Change a setting: ai.provider (none, auto, claude, codex, command),
    /// ai.model, ai.command, ai.agent, ai.dailyLimit. An empty value clears
    /// it.
    Set { key: String, value: String },
}

#[derive(Debug, Args)]
pub struct UiArgs {
    /// Port to listen on (default: any free port).
    #[arg(long, default_value_t = 0)]
    pub port: u16,
    /// Print the address, with the token that opens the UI, instead of
    /// opening a browser.
    #[arg(long, conflicts_with = "app")]
    pub no_browser: bool,
    /// Open in its own window (a Chromium-family browser's app mode) instead
    /// of a browser tab.
    #[arg(long)]
    pub app: bool,
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Only flows with this tag.
    #[arg(short = 't', long)]
    pub tag: Option<String>,
    /// Case-insensitive substring of the name or id.
    #[arg(long)]
    pub name: Option<String>,
    /// Print only ids, one per line.
    #[arg(long, conflicts_with = "json")]
    pub id: bool,
    /// Print a JSON array on one line (for a CI matrix).
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct GetArgs {
    pub flow: String,
}

#[derive(Debug, Args)]
pub struct ValidateArgs {
    /// Files to check (default: every flow in the project).
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, Subcommand)]
pub enum RunsCommand {
    /// List runs, newest first.
    #[command(visible_alias = "ls")]
    List {
        /// Only runs of this flow.
        #[arg(long)]
        flow: Option<String>,
        #[arg(short = 'm', long, default_value_t = 50)]
        max: usize,
        /// Print only run ids.
        #[arg(long)]
        id: bool,
    },
    /// Show one run.
    Get {
        #[command(flatten)]
        run: RunRef,
        /// Write the JSON report to this path.
        #[arg(short = 'o', long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
}

#[derive(Debug, Args)]
pub struct CleanupArgs {
    #[command(flatten)]
    pub run: RunRef,
    /// Print the commands without running them.
    #[arg(long)]
    pub dry_run: bool,
    /// Run without asking.
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct AffectedArgs {
    /// Compare against this ref (its merge base with HEAD).
    #[arg(long, default_value = "origin/main")]
    pub base: String,
    /// Print only flow ids, one per line.
    #[arg(long, conflicts_with = "json")]
    pub id: bool,
    /// Print a JSON array on one line (for a CI matrix).
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct BundleArgs {
    #[command(flatten)]
    pub run: RunRef,
    /// Where to write the zip (default: lest-<flow>-<run>.zip).
    #[arg(short = 'o', long, value_name = "PATH")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    /// Project name.
    #[arg(short = 'n', long)]
    pub name: Option<String>,
    /// Fail instead of asking for missing values.
    #[arg(long)]
    pub non_interactive: bool,
}

#[derive(Debug, Subcommand)]
pub enum SecretsCommand {
    /// Store a secret, read from stdin or an environment variable.
    Create {
        name: String,
        /// Read the value from stdin.
        #[arg(long, conflicts_with = "from_env")]
        stdin: bool,
        /// Read the value from this environment variable.
        #[arg(long, value_name = "VAR")]
        from_env: Option<String>,
        /// Replace an existing value.
        #[arg(long)]
        overwrite: bool,
    },
    /// Show which secrets the project's flows need and whether each resolves.
    #[command(visible_alias = "ls")]
    List,
    /// Remove a secret from the keyring.
    #[command(visible_alias = "rm")]
    Delete {
        name: String,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum DataCommand {
    /// Delete all but the newest runs of each flow.
    Prune {
        /// Runs to keep per flow.
        #[arg(long, default_value_t = 20)]
        keep: usize,
        #[arg(long)]
        dry_run: bool,
    },
    /// Delete every stored run.
    Purge {
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SchemaKind {
    Flow,
    Project,
    Report,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("lest").chain(args.iter().copied()))
    }

    #[test]
    fn a_run_is_named_by_id_or_by_flow() {
        let Some(Command::Bundle(b)) = parse(&["bundle", "--flow", "hello"]).unwrap().command else { panic!() };
        assert_eq!((b.run.run, b.run.flow.as_deref()), (None, Some("hello")));
        let Some(Command::Cleanup(c)) = parse(&["cleanup", "20260101T000000Z"]).unwrap().command else { panic!() };
        assert_eq!(c.run.run.as_deref(), Some("20260101T000000Z"));
        assert!(parse(&["runs", "get"]).is_err(), "a run or --flow is required");
        assert!(parse(&["explain", "r1", "--flow", "hello"]).is_err(), "not both");
    }
}
