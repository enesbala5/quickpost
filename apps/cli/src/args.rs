use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "quickpost",
    version,
    about = "Compose locally or explicitly submit a Quickpost draft",
    after_help = "Commands: compose, toggle, draft show/set/reset/save, post, target list/select, module list/link/unlink, transform, status, receipt.\nUse --skill for the complete automation and safety manual."
)]
pub(crate) struct Cli {
    /// Print the installed automation manual without opening state or a GUI
    #[arg(long, global = true)]
    pub(crate) skill: bool,
    /// Emit JSON, including usage and runtime errors (errors go to stderr)
    #[arg(long, global = true)]
    pub(crate) json: bool,
    #[command(subcommand)]
    pub(crate) command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Open/focus quickpost-ui; optional prefill refuses a nonempty draft
    Compose {
        #[command(flatten)]
        changes: Changes,
        /// Explicitly discard existing contents before prefilling
        #[arg(long)]
        replace: bool,
    },
    /// Show or hide the single resident composer on Hyprland
    Toggle,
    #[command(hide = true)]
    Hide,
    /// Inspect/edit the local draft or explicitly save it to its provider
    Draft {
        #[command(subcommand)]
        command: DraftCommand,
    },
    /// Explicitly publish now, or schedule remotely; works without a GUI
    Post {
        #[command(flatten)]
        changes: Changes,
    },
    /// List destinations or select one, preserving the draft contents
    Target {
        #[command(subcommand)]
        command: TargetCommand,
    },
    /// Manage trusted local publisher/transform/status modules
    Module {
        #[command(subcommand)]
        command: ModuleCommand,
    },
    /// Preview a transform; --apply explicitly saves its result
    Transform {
        id: String,
        #[arg(long)]
        apply: bool,
    },
    /// Run a status module on the current draft (never publishes)
    Status { id: String },
    /// Show the last submission receipt, including reference, URL and time
    Receipt,
}

#[derive(Debug, Subcommand)]
pub(crate) enum DraftCommand {
    /// Show the local draft and revision
    Show,
    /// Update supplied fields; append images unless --clear-images is given
    Set(Changes),
    /// Explicitly reset the local draft at its current revision
    Reset,
    /// Explicitly invoke the selected provider's draft method (never posts)
    Save,
}

#[derive(Debug, Subcommand)]
pub(crate) enum TargetCommand {
    /// List publisher destinations and the active selection
    List,
    /// Select publisher:platform:account, publisher:platform, or platform
    Select { selector: String },
}

#[derive(Debug, Subcommand)]
pub(crate) enum ModuleCommand {
    /// List linked modules and their destinations
    List,
    /// Trust and link a local module directory (modules execute local code)
    Link { directory: PathBuf },
    /// Unlink a module without silently changing the selected publisher
    Unlink { id: String },
}

#[derive(Debug, Default, Args)]
pub(crate) struct Changes {
    /// Replace text verbatim (use --text '' to clear it)
    #[arg(long, allow_hyphen_values = true)]
    pub(crate) text: Option<String>,
    /// Import an image into managed storage; may be repeated
    #[arg(long, value_name = "PATH")]
    pub(crate) image: Vec<PathBuf>,
    /// Select publisher:platform:account, publisher:platform, or platform
    #[arg(long)]
    pub(crate) target: Option<String>,
    /// RFC 3339 time with explicit offset; validated by core/provider
    #[arg(long, conflicts_with = "clear_schedule")]
    pub(crate) schedule: Option<String>,
    /// Remove the intended schedule
    #[arg(long)]
    pub(crate) clear_schedule: bool,
    /// Remove existing attachments before adding --image values
    #[arg(long)]
    pub(crate) clear_images: bool,
}
