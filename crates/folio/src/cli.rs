//! The command line (SPEC §5). Exit codes: 0 ok, 2 bad usage, 3 not found, 4 refused,
//! 5 precondition failed, 6 not folio, 7 check errors.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::host::binding::{Access, Kind};

#[derive(Parser, Debug)]
#[command(
    name = "folio",
    version,
    about = "A plan or a Draft discussed while it is read: a Markdown file, a window and a question queue for the agent."
)]
pub struct Cli {
    /// Who does the op; each command has its own default (the person for ask, reply,
    /// kind, accept, reject, reopen, done; the agent for the rest).
    #[arg(long = "as", global = true, value_enum)]
    pub who: Option<Who>,
    /// With none: the list of unfinished documents, in a window.
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Who {
    Person,
    Agent,
}

/// How the window looks over CM.app's look.
#[derive(clap::Args, Clone, Debug, Default, PartialEq, Eq)]
pub struct LookArgs {
    /// A built-in theme (cm, mono, colour, nord, rose_pine, dracula, catppuccin, solarized,
    /// gruvbox, tokyo_night, everforest, github, one) or a theme file (CM's .toml, a VS Code
    /// .json, a base16 .yaml).
    #[arg(long, value_name = "ID")]
    pub theme: Option<String>,
    #[arg(long, value_enum)]
    pub mode: Option<ModeArg>,
    /// The text size in points: 13, 15, 17 or 20.
    #[arg(long, value_name = "N")]
    pub size: Option<u32>,
}

/// Light, dark, as the system, or the opposite of the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ModeArg {
    Light,
    Dark,
    System,
    Inverted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum GroupArg {
    Open,
    Recent,
    Done,
}

/// What a message of the person asks for: an answer or work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum KindArg {
    Question,
    Instruction,
}

/// Why the agent changes a block. The window shows it with the change until the person has read
/// it; the document does not keep it. folio never guesses a reason.
#[derive(clap::Args, Clone, Debug, Default, PartialEq, Eq)]
pub struct ReasonArgs {
    /// Why, in a few words (at most 300 characters).
    #[arg(long, value_name = "TEXT")]
    pub reason: Option<String>,
    /// The person's instruction that asked for it, by its message id.
    #[arg(long, value_name = "MSG")]
    pub reason_message: Option<String>,
    /// The decision whose answer asks for it.
    #[arg(long, value_name = "BLOCK", requires = "reason_choice")]
    pub reason_decision: Option<String>,
    /// That answer: the chosen option by its label, id or number, or `own` for an own answer.
    /// Refused when it is not the answer of the decision now.
    #[arg(long, value_name = "OPTION", requires = "reason_decision")]
    pub reason_choice: Option<String>,
}

/// A text argument: the words, or `-` for stdin.
pub type Text = String;

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Make a new folio file and print its path; BODY (or `-` for stdin) is the Markdown after
    /// the front matter. With no FILE it goes to `.folio/` at the root of the project (the
    /// nearest folder up with `.git` or `.jj`), else to `~/folio/`, named by its title.
    New {
        file: Option<PathBuf>,
        #[arg(long)]
        title: Option<String>,
        /// Overwrite a file that exists.
        #[arg(long, requires = "file")]
        force: bool,
        /// Read the body from stdin, also with no FILE.
        #[arg(long, conflicts_with = "body")]
        stdin: bool,
        body: Option<Text>,
    },
    /// The documents of this computer: their state, waiting decisions, whether an agent
    /// listens, and where they are.
    List {
        /// open: not done, changed last first; recent: all, opened last first; done.
        #[arg(long, value_enum, default_value_t = GroupArg::Recent)]
        group: GroupArg,
        /// Only titles with this text in them, in any case.
        #[arg(long, value_name = "TEXT")]
        search: Option<String>,
        /// A JSON array.
        #[arg(long)]
        json: bool,
    },
    /// Make the file folio (front matter, id lines); with --ids also give headings ids.
    Fmt {
        file: PathBuf,
        /// Show the change, write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Give every top-level heading with no id one (`{#b1}`); refused when that would
        /// move threads to another block.
        #[arg(long)]
        ids: bool,
    },
    /// The document: blocks with their versions, decisions, threads, what holds Done.
    Show {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Write a clean copy to a new file: ordinary Markdown with the answers of the decisions and
    /// nothing that only folio reads. The document stays as it is; a file that is there is never
    /// overwritten (exit 4).
    Export {
        file: PathBuf,
        /// The new file, in a folder that is there.
        #[arg(long, value_name = "PATH")]
        output: PathBuf,
        /// Keep the options that were not chosen.
        #[arg(long)]
        include_options: bool,
        /// Put the discussion of each block after it, and what has no place in the text at the
        /// end.
        #[arg(long)]
        include_discussion: bool,
    },
    /// Problems of the file with line numbers. Exit 6: not folio; 7: errors.
    Check { file: PathBuf },
    /// Open the window on a folio file or on ordinary Markdown, whose text folio never changes.
    /// It looks as CM.app (its theme, mode and text size, followed live);
    /// the flags override.
    Open {
        file: PathBuf,
        #[command(flatten)]
        look: LookArgs,
        /// The window of a `folio review`, which starts it.
        #[arg(long, hide = true)]
        review: bool,
        /// Only the panel after Done, which the window of the document starts as it closes.
        #[arg(long, hide = true, conflicts_with = "review")]
        completed: bool,
    },
    /// The person asks about a block, or some words of it.
    Ask {
        file: PathBuf,
        block: String,
        /// The words to ask about (found in the source, else as drawn).
        #[arg(long, conflicts_with = "range")]
        quote: Option<String>,
        /// Characters START..END of the block text (of the part's, with --part).
        #[arg(long)]
        range: Option<String>,
        /// The part of a decision the words are in: question, option_label, option_text, own
        /// or reason. With none: the words of the block (a decision's answer).
        #[arg(long)]
        part: Option<String>,
        /// The option of an option_label or option_text: its id (`o0001`), label or number.
        #[arg(long, requires = "part")]
        option: Option<String>,
        /// It is an instruction, work for the agent, not a question.
        #[arg(long)]
        instruction: bool,
        text: Text,
    },
    /// The person goes on in a thread.
    Reply {
        file: PathBuf,
        /// The thread (or one of its messages).
        #[arg(long)]
        to: String,
        /// It is an instruction, work for the agent, not a question.
        #[arg(long)]
        instruction: bool,
        text: Text,
    },
    /// The person says what their message asks for, also in a closed thread: an instruction
    /// made a question is withdrawn, a message made an instruction again is new work.
    Kind {
        file: PathBuf,
        /// The person's message.
        message: String,
        #[arg(value_enum)]
        kind: KindArg,
    },
    /// The agent says what came of an instruction, after the work; only this completes it, also
    /// in a closed thread. The same report again changes nothing.
    Report {
        file: PathBuf,
        /// The instruction, by its message id.
        #[arg(long, value_name = "MSG")]
        to: String,
        /// Its `activation` in the event or in `pending`; refused when the person has taken
        /// the instruction back or given it again since.
        #[arg(long, value_name = "N")]
        activation: u32,
        /// It is not done; TEXT says why.
        #[arg(long)]
        not_performed: bool,
        /// What changed, or why nothing did; `-` for stdin.
        text: Text,
    },
    /// The agent answers a question; the same answer again changes nothing.
    Answer {
        file: PathBuf,
        #[arg(long)]
        to: String,
        text: Text,
    },
    /// The agent suggests new words for the thread's quote, made on block version BASE.
    Suggest {
        file: PathBuf,
        #[arg(long)]
        to: String,
        #[arg(long)]
        base: String,
        text: Text,
    },
    /// The agent rewrites a block made on version BASE; TEXT is the body as the file has it
    /// (for a decision: question, task list, reason).
    Revise {
        file: PathBuf,
        block: String,
        #[arg(long)]
        base: String,
        #[arg(long)]
        heading: Option<String>,
        /// Blocks it depends on, comma separated.
        #[arg(long)]
        depends_on: Option<String>,
        #[command(flatten)]
        why: ReasonArgs,
        text: Text,
    },
    /// Take out a block read at version BASE. Refused while it has a thread, open or closed, or
    /// another block depends on it, and to the agent when the person decided it.
    Remove {
        file: PathBuf,
        block: String,
        /// The block's content version, from `show`.
        #[arg(long)]
        base: String,
        #[command(flatten)]
        why: ReasonArgs,
    },
    /// Add a block; TEXT is its body as the file has it.
    Add {
        file: PathBuf,
        block: String,
        #[arg(long)]
        after: Option<String>,
        #[arg(long)]
        heading: Option<String>,
        /// goal, what, bounds, check or finding_out.
        #[arg(long)]
        section: Option<String>,
        /// The body is a decision.
        #[arg(long)]
        decision: bool,
        /// irreversible, scope or norec: the decision waits for the person.
        #[arg(long)]
        waits: Option<String>,
        /// The choice changes how the product behaves.
        #[arg(long)]
        product: bool,
        #[arg(long)]
        depends_on: Option<String>,
        #[command(flatten)]
        why: ReasonArgs,
        text: Text,
    },
    /// Choose an option of a decision (its label or number), or write an own answer.
    Pick {
        file: PathBuf,
        block: String,
        #[arg(required_unless_present = "own")]
        option: Option<String>,
        #[arg(long, conflicts_with = "option")]
        own: Option<String>,
        /// The decision's content version: the pick is refused if it moved on.
        #[arg(long)]
        base: Option<String>,
    },
    /// The person accepts a suggestion.
    Accept {
        file: PathBuf,
        suggestion: String,
        #[arg(long)]
        base: Option<String>,
    },
    /// The person rejects a suggestion.
    Reject { file: PathBuf, suggestion: String },
    /// Close a thread.
    Close { file: PathBuf, thread: String },
    /// Reopen a thread, or with no thread the document after Done.
    Reopen { file: PathBuf, thread: Option<String> },
    /// The person finishes the document (only when nothing holds it).
    Done { file: PathBuf },
    /// The result: chosen options, suggestions, open threads, the text, every instruction with
    /// its state, and the work that remains.
    Result {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// The tasks of a finished document: opens the window with their preview, where the person
    /// corrects them and may create them in CM, on GitHub or in a Markdown file. No option,
    /// input or variable creates a task: only the person's press in that window does.
    Tasks {
        file: PathBuf,
        /// Print the preview (tasks, sources, dependencies, states, links, errors) and open
        /// nothing. It only reads.
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        look: LookArgs,
    },
    /// Every question that waits for an answer and every open instruction, of closed threads too.
    Pending {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Events after CURSOR (with none: every pending question, open instruction and unfinished
    /// choice) or the next ones, waiting up to the timeout; prints the new cursor. A choice or
    /// an instruction before CURSOR that nobody works on comes again (`"again": true`).
    Wait {
        file: PathBuf,
        #[arg(long)]
        since: Option<u64>,
        /// Seconds.
        #[arg(long, default_value_t = 30)]
        timeout: u64,
        #[arg(long)]
        json: bool,
    },
    /// Open the window and print events as JSON lines until Done; the last line is the
    /// result. For Claude Code's Monitor. It ends at Done; the window stays with the tasks of
    /// the document until the person leaves them.
    Review {
        file: PathBuf,
        /// A file the agent worked from, for the window.
        #[arg(long)]
        context: Option<PathBuf>,
        /// Print events only, open no window.
        #[arg(long)]
        no_window: bool,
        /// Go on after an earlier review: unfinished choices and open instructions once more,
        /// then events after this cursor; no second window.
        #[arg(long)]
        resume: Option<u64>,
        /// JSON lines (they always are; kept for agents that ask for it).
        #[arg(long)]
        json: bool,
    },
    /// The agent saw a question or an instruction (--to) or a choice (--block, --event) and works
    /// on it: the window shows it. Only this call acknowledges a choice or an instruction;
    /// reading events does not, and it completes no instruction.
    #[command(group = clap::ArgGroup::new("target").required(true).args(["to", "block"]))]
    Working {
        file: PathBuf,
        /// The question or instruction, by its message id.
        #[arg(long, value_name = "MSG")]
        to: Option<String>,
        /// The decision whose choice it is.
        #[arg(long, value_name = "ID", requires = "event")]
        block: Option<String>,
        /// The id of the `pick` event; refused when the person has chosen again since.
        #[arg(long, value_name = "N", requires = "block")]
        event: Option<u64>,
        /// A block it rewrites now because of the choice (repeat for more). A new list
        /// replaces the earlier one.
        #[arg(long, value_name = "BLOCK", requires = "block")]
        rewrite: Vec<String>,
        /// It finished with the choice, also when no text had to change: blocks marked
        /// `rewrite` for this choice alone are free.
        #[arg(long, requires = "block", conflicts_with = "rewrite")]
        complete: bool,
        /// What it does, in a few words, for the window.
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Print the agent skill (`skills/folio/SKILL.md`, built in).
    Skill,
    /// Put the skill where an agent reads it, or take it away; say which agent answers a
    /// document, so that the person can call it from the window.
    Agent {
        #[command(subcommand)]
        action: AgentAction,
    },
    /// Open documents to your own devices through a blindrelay service (docs/relay.md). Off until
    /// you turn it on for a document; the window has the same controls.
    Share {
        #[command(subcommand)]
        action: ShareAction,
    },
    /// Print the completions of a shell (bash, zsh, fish, elvish, powershell).
    Completions {
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

#[derive(Subcommand, Debug)]
pub enum ShareAction {
    /// Print the address of the service, or set it: a host name, `wss://HOST`, or `ws://…` for a
    /// trial on this computer. A new address voids the open invitations.
    Address { address: Option<String> },
    /// Allow devices to be let in to the document. The first one starts the helper, a process
    /// that keeps one connection out to the service after the window closes.
    On { file: PathBuf },
    /// Print a code that lets one device in to this document, as a QR code and as text. It works
    /// once, within five minutes.
    Invite {
        file: PathBuf,
        /// `{"id", "code", "expires"}`, with no picture.
        #[arg(long)]
        json: bool,
    },
    /// Make an open invitation void, by its id.
    Cancel { invitation: String },
    /// Every device that was let in: whether it is connected, and what it may open.
    Devices {
        #[arg(long)]
        json: bool,
    },
    /// Take all access from a device and end its sessions, by its id.
    Revoke { device: String },
    /// End the access of every device to the document, and its invitations.
    Off {
        #[arg(required_unless_present = "all")]
        file: Option<PathBuf>,
        /// To every document; the helper ends.
        #[arg(long, conflicts_with = "file")]
        all: bool,
    },
    /// The service, the helper and its connection, the shared documents.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// End all access, then the helper. It does not start again by itself.
    Stop,
    /// The helper itself; folio starts it.
    #[command(hide = true)]
    Helper,
}

#[derive(Subcommand, Debug)]
pub enum AgentAction {
    /// Write the skill for the agent (only when it differs); prints its path.
    Install(AgentArgs),
    /// Remove the skill's folder, when its SKILL.md is folio's.
    Uninstall(AgentArgs),
    /// Say which agent answers the document: the person can then call this very conversation
    /// back from the window. It starts nothing and allows nothing: the person is asked first.
    /// Kept in the user's private folder, never in the document.
    Bind(BindArgs),
    /// Forget the agent of the document, and what the person allowed.
    Unbind { file: PathBuf },
    /// Show the agent of the document and its limits.
    Binding {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Keep a run the window started.
    #[command(hide = true)]
    Serve {
        #[arg(long)]
        run: String,
        file: PathBuf,
    },
}

#[derive(clap::Args, Debug)]
pub struct BindArgs {
    pub file: PathBuf,
    /// `other` is a program that speaks folio's call protocol (docs/commands.md).
    #[arg(value_enum)]
    pub agent: Kind,
    /// The exact id of this conversation. Without it the person is asked to begin a new one.
    #[arg(long, value_name = "ID")]
    pub conversation: Option<String>,
    /// What the called agent may do, never more than this conversation may: `read` the folder,
    /// or `edit` its files too. Both answer with folio's commands.
    #[arg(long, value_enum)]
    pub access: Access,
    /// The agent's program; `claude` and `codex` are found in PATH.
    #[arg(long, value_name = "PATH")]
    pub program: Option<PathBuf>,
    /// The folder it works in; the current one by default.
    #[arg(long, value_name = "DIR")]
    pub directory: Option<PathBuf>,
    /// How the window calls it (for `other`).
    #[arg(long)]
    pub name: Option<String>,
    /// A rule of what it may never touch, as Claude Code writes it (repeat for more). The rules
    /// of its settings are taken by themselves.
    #[arg(long, value_name = "RULE")]
    pub deny: Vec<String>,
    /// A variable of the window's environment it needs, by name (repeat for more). The person
    /// sees the names; the values are never kept.
    #[arg(long, value_name = "NAME")]
    pub pass_env: Vec<String>,
}

#[derive(clap::Args, Debug)]
pub struct AgentArgs {
    #[arg(value_enum)]
    pub agent: crate::agent::Agent,
    /// For the user (`$CLAUDE_CONFIG_DIR` or `~/.claude`, `~/.agents`), not the project.
    #[arg(long)]
    pub global: bool,
    #[arg(long)]
    pub json: bool,
}
