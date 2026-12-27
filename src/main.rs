use ph::{ai, config, context, db, hook, importer, mcp, sapiens, setup};

use clap::{Parser, Subcommand};
use config::{
    load_config_from, ph_home_dir, print_version, resolve_db_path, resolve_endpoint,
    resolve_redact_secrets, resolve_sapiens_scope, resolve_sapiens_url, save_config_to,
};
use context::build_project_context;
use db::PhStore;
use hook::{project_name_from_cwd, run_hook};
use mcp::run_mcp_stdio;
use owo_colors::OwoColorize;
use setup::{run_setup, SetupOptions};
use std::path::PathBuf;
use tokio::runtime::Runtime;

#[derive(Parser)]
#[command(
    name = "ph",
    version,
    about = "Pure-Rust local-first CLI and MCP server for AI coding history & memories"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Show version and active configuration summary
    Version,
    /// Interactive setup wizard (~/.ph/config.json) or install hooks for a tool
    Setup {
        /// Optional tool target: claude, codex, gemini, agy, opencode, all
        target: Option<String>,
        /// Print hook entry points without installing anything
        #[arg(long)]
        guide: bool,
        /// Show planned hook installation without writing files
        #[arg(long)]
        dry_run: bool,
        /// Overwrite existing ph hook scripts and config entries
        #[arg(long)]
        force: bool,
    },
    /// Capture hook payload from stdin or flags
    Hook {
        tool: String,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        response: Option<String>,
        #[arg(long, visible_alias = "workdir")]
        cwd: Option<PathBuf>,
    },
    /// Search captured interactions (BM25 full-text)
    Search {
        query: Vec<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        tool: Option<String>,
        #[arg(long, default_value_t = 15)]
        limit: usize,
        #[arg(long)]
        semantic: bool,
        #[arg(long)]
        json: bool,
    },
    /// Inspect an interaction by ID
    Show {
        id: u64,
        #[arg(long)]
        prompt: bool,
        #[arg(long)]
        full: bool,
        #[arg(long)]
        json: bool,
    },
    /// Show recent interactions
    Last {
        #[arg(default_value_t = 10)]
        limit: usize,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        tool: Option<String>,
    },
    /// Toggle star on an interaction
    Star { id: u64 },
    /// Remove non-starred interactions older than N days
    Cleanup {
        #[arg(long, default_value_t = 90)]
        days: u64,
        #[arg(long)]
        dry_run: bool,
    },
    /// Build project context (local memories + optional Sapiens + recent interactions)
    Context {
        query: Vec<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value_t = 4000)]
        budget: usize,
        #[arg(long)]
        json: bool,
    },
    /// Manage durable memories and optional Sapiens sync
    Memory {
        #[command(subcommand)]
        action: MemoryCmd,
    },
    /// Configure and query optional Sapiens memory service
    Sapiens {
        #[command(subcommand)]
        action: SapiensCmd,
    },
    /// Show or update ~/.ph/config.json
    #[command(visible_alias = "settings")]
    Config {
        #[command(subcommand)]
        action: Option<ConfigCmd>,
    },
    /// Show storage and sync status
    Status,
    /// Run diagnostics across config, redb store, and Sapiens
    Doctor,
    /// Run MCP stdio server (5 tools)
    Mcp,
    /// Import existing AI CLI histories (claude, codex, gemini, agy, opencode, all)
    Import {
        tool: String,
        #[arg(long)]
        path: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Wrap an AI CLI invocation and capture it
    Wrap { tool: String, args: Vec<String> },
    /// List available models from the configured LLM endpoint
    Models,
    /// Analyze an interaction using the configured LLM
    Analyze {
        id: u64,
        #[arg(long)]
        save: bool,
        #[arg(long)]
        json: bool,
    },
    /// Compute local vector embeddings for interactions without embeddings
    EmbedAll {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// List captured sessions grouped by session ID
    Sessions {
        #[arg(default_value_t = 15)]
        limit: usize,
        #[arg(long = "limit", value_name = "LIMIT")]
        explicit_limit: Option<usize>,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Show chronological timeline of interactions
    Timeline {
        #[arg(default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Export interactions as JSON or Markdown
    Export {
        #[arg(long, default_value = "md")]
        format: String,
        #[arg(long, default_value_t = 1000)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Compact the redb database file
    Vacuum,
    /// Push curated (starred) interactions & pending memories to Sapiens
    Remote {
        #[command(subcommand)]
        action: RemoteCmd,
    },
    /// Wrap an unknown command directly as an AI CLI tool
    #[command(external_subcommand)]
    External(Vec<String>),
}

#[derive(Subcommand)]
enum RemoteCmd {
    Push {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
    },
    Status,
}

#[derive(Subcommand)]
enum MemoryCmd {
    Add {
        content: Vec<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value = "note")]
        kind: String,
        #[arg(long, default_value = "project")]
        scope: String,
        #[arg(long, default_value = "normal")]
        sensitivity: String,
    },
    List {
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    Search {
        query: Vec<String>,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    Forget {
        id: u64,
    },
    Restore {
        id: u64,
    },
    Show {
        id: u64,
    },
    Retry,
    Undo {
        id: u64,
    },
    Sync,
}

#[derive(Subcommand)]
enum SapiensCmd {
    On,
    Off,
    Url {
        value: String,
    },
    Scope {
        value: String,
    },
    Token {
        value: String,
    },
    Test,
    Search {
        query: Vec<String>,
        #[arg(long, default_value_t = 5)]
        limit: usize,
    },
    Remember {
        text: Vec<String>,
    },
    Facts {
        #[arg(long, value_delimiter = ',')]
        keys: Vec<String>,
    },
    FactSet {
        key: String,
        value: Vec<String>,
    },
    FactDel {
        key: String,
    },
}

#[derive(Subcommand)]
enum ConfigCmd {
    Set { key: String, value: Vec<String> },
}

fn print_guide() {
    println!(
        "{} {} — {}",
        "ph".cyan().bold(),
        format!("v{}", env!("CARGO_PKG_VERSION")).dimmed(),
        "Pure-Rust local-first AI history & project memory CLI".bright_white()
    );
    println!("\nQuick workflow:");
    println!(
        "  {}        Interactive setup wizard (~/.ph/config.json)",
        "ph setup".bold()
    );
    println!(
        "  {}      Show version, DB path, endpoint/model, and Sapiens status",
        "ph version".bold()
    );
    println!(
        "  {}   List recent interactions with #ID",
        "ph last --all".bold()
    );
    println!(
        "  {}  Full-text BM25 search over captured history",
        "ph search <q>".bold()
    );
    println!(
        "  {}     Inspect interaction metadata (use --prompt / --full)",
        "ph show <id>".bold()
    );
    println!(
        "  {}  Combined local + Sapiens project context",
        "ph context [q]".bold()
    );
    println!(
        "  {}   Manage durable memories & Sapiens sync",
        "ph memory ...".bold()
    );
    println!(
        "  {}          Start 5-tool MCP stdio server",
        "ph mcp".bold()
    );
    println!("  {}       Full CLI reference", "ph --help".bold());
}

fn truncate(s: &str, max: usize) -> String {
    let clean = s.replace('\n', " ");
    let mut chars = clean.chars();
    let head: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{}...", head)
    } else {
        head
    }
}

fn print_truncation_notice<T>(page: &db::Page<T>) {
    if let Some(next) = page.next_offset {
        eprintln!(
            "{}",
            format!(
                "Truncated: showing {} of {} results; use --offset {} for the next page.",
                page.items.len(),
                page.total_scanned,
                next
            )
            .yellow()
        );
    }
}

fn ph_debug_enabled() -> bool {
    std::env::var("PH_DEBUG")
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            !v.is_empty() && v != "0" && v != "false" && v != "no"
        })
        .unwrap_or(false)
}

fn debug_diag(message: &str) {
    if ph_debug_enabled() {
        eprintln!("{}", format!("ph debug: {}", message).dimmed());
    }
}

fn record_sync_failure(store: &PhStore, stage: &str, err: &str) {
    debug_diag(&format!("{} failed: {}", stage, err));
    if let Err(e) = store.record_sync_failure() {
        debug_diag(&format!("failed to record sync_failures counter: {}", e));
    }
}

fn hook_failure(
    stage: &str,
    tool: &str,
    db_path: &std::path::Path,
    err: &str,
    store: Option<&PhStore>,
) -> ! {
    if let Some(store) = store {
        if let Err(e) = store.record_dropped_capture() {
            debug_diag(&format!("failed to record dropped_captures counter: {}", e));
        }
    }
    eprintln!(
        "{}",
        format!("ph hook: {} for {} failed: {}", stage, tool, err).red()
    );
    if ph_debug_enabled() {
        eprintln!(
            "{}",
            format!(
                "ph hook debug: stage={} tool={} db={}",
                stage,
                tool,
                db_path.display()
            )
            .dimmed()
        );
    } else {
        eprintln!(
            "{}",
            "ph hook: set PH_DEBUG=1 for diagnostic details.".dimmed()
        );
    }
    std::process::exit(1);
}

fn main() {
    let cli = Cli::parse();
    let home = ph_home_dir();
    let mut cfg = load_config_from(&home);
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let current_project = project_name_from_cwd(&cwd);

    let Some(cmd) = cli.command else {
        print_guide();
        return;
    };

    match cmd {
        Commands::Version => print_version(&cfg, &home),
        Commands::Setup {
            target,
            guide,
            dry_run,
            force,
        } => {
            if guide {
                setup::print_hook_setup(target.as_deref().unwrap_or("all"));
                return;
            }
            let opts = SetupOptions {
                dry_run,
                force,
                ..SetupOptions::default()
            };
            if let Err(e) = run_setup(&home, target.as_deref(), &opts) {
                eprintln!("{}", e.red());
                std::process::exit(1);
            }
        }
        Commands::Hook {
            tool,
            prompt,
            response,
            cwd: hook_cwd,
        } => {
            let db_path = resolve_db_path(&cfg, &home);
            let store = match PhStore::open_with_config(&db_path, &cfg) {
                Ok(s) => s,
                Err(e) => hook_failure("open database", &tool, &db_path, &e, None),
            };
            if let Err(e) = run_hook(
                &store,
                &cfg,
                &tool,
                prompt.as_deref(),
                response.as_deref(),
                hook_cwd.as_deref(),
            ) {
                hook_failure("capture interaction", &tool, &db_path, &e, Some(&store));
            }
        }
        Commands::Search {
            query,
            project,
            all,
            tool,
            limit,
            semantic,
            json,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let proj_filter = if all {
                None
            } else {
                Some(project.as_deref().unwrap_or(&current_project))
            };
            let q = query.join(" ");
            let hits = if semantic && !q.trim().is_empty() {
                let rt = Runtime::new().unwrap();
                let qvec = rt.block_on(ai::fetch_embedding(&cfg, &q)).ok();
                store.search_hybrid(&q, qvec.as_deref(), proj_filter, tool.as_deref(), limit)
            } else {
                store.search_interactions(&q, proj_filter, tool.as_deref(), limit)
            }
            .unwrap_or_else(|e| {
                eprintln!("{}", e.red());
                std::process::exit(1);
            });
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&hits).unwrap_or_default()
                );
                return;
            }
            if hits.is_empty() {
                println!("{}", "No matching interactions.".dimmed());
                return;
            }
            for it in hits {
                let star = if it.starred { "★ " } else { "" };
                println!(
                    "{} {} [{}] {} {}",
                    format!("#{}", it.id).cyan().bold(),
                    star.yellow(),
                    it.tool.magenta(),
                    it.project.dimmed(),
                    truncate(&it.prompt, 90)
                );
            }
        }
        Commands::Show {
            id,
            prompt,
            full,
            json,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let Some(it) = store.get_interaction(id).unwrap_or(None) else {
                eprintln!("Interaction #{} not found.", id);
                std::process::exit(1);
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&it).unwrap_or_default());
                return;
            }
            println!(
                "{}  tool={}  project={}  workdir={}",
                format!("#{}", it.id).cyan().bold(),
                it.tool.magenta(),
                it.project.bold(),
                it.workdir.dimmed()
            );
            if prompt || full {
                println!("\n{}\n{}", "Prompt:".cyan().bold(), it.prompt);
            }
            if full {
                println!("\n{}\n{}", "Response:".green().bold(), it.response);
            } else if !prompt {
                println!("Use `--prompt`, `--full`, or `--json` to inspect body.");
            }
        }
        Commands::Last {
            limit,
            project,
            all,
            tool,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let proj_filter = if all {
                None
            } else {
                Some(project.as_deref().unwrap_or(&current_project))
            };
            let items = store
                .list_recent(limit, proj_filter, tool.as_deref())
                .unwrap_or_default();
            if items.is_empty() {
                println!("{}", "No interactions recorded yet.".dimmed());
                return;
            }
            for it in items {
                println!(
                    "{} [{}] {} {}",
                    format!("#{}", it.id).cyan().bold(),
                    it.tool.magenta(),
                    it.project.dimmed(),
                    truncate(&it.prompt, 90)
                );
            }
        }
        Commands::Star { id } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            match store.toggle_star(id) {
                Ok(Some(true)) => println!("Starred #{}", id),
                Ok(Some(false)) => println!("Unstarred #{}", id),
                Ok(None) => {
                    eprintln!("Interaction #{} not found.", id);
                    std::process::exit(1);
                }
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
        Commands::Cleanup { days, dry_run } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            match store.cleanup_older_than(days, dry_run) {
                Ok(n) if dry_run => println!("Dry run: {} interactions would be removed.", n),
                Ok(n) => println!("Removed {} interactions older than {} days.", n, days),
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
        Commands::Context {
            query,
            project,
            budget,
            json,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let proj = project.as_deref().unwrap_or(&current_project);
            let q = query.join(" ");
            let rt = Runtime::new().unwrap();
            let bundle = rt
                .block_on(build_project_context(
                    &store,
                    &cfg,
                    proj,
                    if q.is_empty() { None } else { Some(&q) },
                    budget,
                ))
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&bundle).unwrap_or_default()
                );
            } else {
                print!("{}", bundle.formatted);
            }
        }
        Commands::Memory { action } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let rt = Runtime::new().unwrap();
            match action {
                MemoryCmd::Add {
                    content,
                    project,
                    kind,
                    scope,
                    sensitivity,
                } => {
                    let text = content.join(" ");
                    if text.trim().is_empty() {
                        eprintln!("Usage: ph memory add <content>");
                        std::process::exit(1);
                    }
                    let text = if resolve_redact_secrets(&cfg) {
                        db::redact_secrets(&text)
                    } else {
                        text
                    };
                    let proj = project.as_deref().unwrap_or(&current_project);
                    let sync_status = if cfg.sapiens_auto_sync
                        && sensitivity != "sensitive"
                        && resolve_sapiens_url(&cfg).is_some()
                    {
                        match rt.block_on(sapiens::propose_memory(&cfg, &text, Some(&scope))) {
                            Ok(_) => "synced",
                            Err(e) => {
                                record_sync_failure(&store, "sapiens propose_memory", &e);
                                "pending"
                            }
                        }
                    } else {
                        "local"
                    };
                    let rec = store
                        .add_memory(proj, &scope, &kind, &sensitivity, &text, None, sync_status)
                        .unwrap_or_else(|e| {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        });
                    println!(
                        "Saved memory {} ({}, sync={})",
                        format!("#{}", rec.id).cyan().bold(),
                        rec.project,
                        rec.hub_sync_status
                    );
                }
                MemoryCmd::List {
                    project,
                    all,
                    limit,
                    offset,
                } => {
                    let proj = if all {
                        None
                    } else {
                        Some(project.as_deref().unwrap_or(&current_project))
                    };
                    let page = store
                        .list_memories_page(proj, false, offset, limit)
                        .unwrap_or_else(|e| {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        });
                    print_truncation_notice(&page);
                    for m in page.items {
                        println!(
                            "{} [{}·{}] {}",
                            format!("#{}", m.id).cyan().bold(),
                            m.kind.magenta(),
                            m.hub_sync_status.dimmed(),
                            truncate(&m.content, 90)
                        );
                    }
                }
                MemoryCmd::Search {
                    query,
                    project,
                    limit,
                    offset,
                } => {
                    let q = query.join(" ");
                    let page = store
                        .search_memories_page(&q, project.as_deref(), offset, limit)
                        .unwrap_or_else(|e| {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        });
                    print_truncation_notice(&page);
                    for m in page.items {
                        println!(
                            "{} [{}] {}",
                            format!("#{}", m.id).cyan().bold(),
                            m.project.dimmed(),
                            truncate(&m.content, 90)
                        );
                    }
                }
                MemoryCmd::Forget { id } => {
                    if store.set_memory_forgotten(id, true).unwrap_or(false) {
                        println!("Marked memory #{} as forgotten.", id);
                    } else {
                        eprintln!("Memory #{} not found.", id);
                    }
                }
                MemoryCmd::Restore { id } => {
                    if store.set_memory_forgotten(id, false).unwrap_or(false) {
                        println!("Restored memory #{}.", id);
                    } else {
                        eprintln!("Memory #{} not found.", id);
                    }
                }
                MemoryCmd::Show { id } => match store.get_memory(id).unwrap_or(None) {
                    Some(m) => println!("{}", serde_json::to_string_pretty(&m).unwrap_or_default()),
                    None => {
                        eprintln!("Memory #{} not found.", id);
                        std::process::exit(1);
                    }
                },
                MemoryCmd::Undo { id } => {
                    if store.delete_memory(id).unwrap_or(false) {
                        println!("Deleted memory #{}.", id);
                    } else {
                        eprintln!("Memory #{} not found.", id);
                    }
                }
                MemoryCmd::Sync | MemoryCmd::Retry => {
                    if resolve_sapiens_url(&cfg).is_none() {
                        eprintln!("Sapiens URL not configured.");
                        std::process::exit(1);
                    }
                    let pending = store
                        .pending_memories_page(0, usize::MAX)
                        .unwrap_or_else(|e| {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        })
                        .items;
                    let mut synced = 0usize;
                    for m in pending {
                        match rt.block_on(sapiens::propose_memory(&cfg, &m.content, Some(&m.scope)))
                        {
                            Ok(_) => {
                                let _ = store.set_memory_sync_status(m.id, "synced");
                                synced += 1;
                            }
                            Err(e) => record_sync_failure(
                                &store,
                                &format!("sapiens propose_memory for memory #{}", m.id),
                                &e,
                            ),
                        }
                    }
                    println!("Synced {} pending memories to Sapiens.", synced);
                }
            }
        }
        Commands::Sapiens { action } => {
            let rt = Runtime::new().unwrap();
            match action {
                SapiensCmd::On => {
                    cfg.sapiens_enabled = true;
                    save_config_to(&home, &cfg).unwrap();
                    println!("Sapiens integration: {}", "on".green().bold());
                }
                SapiensCmd::Off => {
                    cfg.sapiens_enabled = false;
                    save_config_to(&home, &cfg).unwrap();
                    println!("Sapiens integration: {}", "off".yellow());
                }
                SapiensCmd::Url { value } => {
                    if value == "unset" {
                        cfg.sapiens_url = None;
                        cfg.sapiens_enabled = false;
                    } else {
                        cfg.sapiens_url = Some(value.clone());
                        cfg.sapiens_enabled = true;
                    }
                    save_config_to(&home, &cfg).unwrap();
                    println!(
                        "sapiens_url = {} (enabled={})",
                        cfg.sapiens_url.as_deref().unwrap_or("unset"),
                        cfg.sapiens_enabled
                    );
                }
                SapiensCmd::Scope { value } => {
                    cfg.sapiens_scope = Some(value.clone());
                    save_config_to(&home, &cfg).unwrap();
                    println!("sapiens_scope = {}", resolve_sapiens_scope(&cfg));
                }
                SapiensCmd::Token { value } => {
                    cfg.sapiens_token = if value == "unset" { None } else { Some(value) };
                    save_config_to(&home, &cfg).unwrap();
                    println!("Updated sapiens_token.");
                }
                SapiensCmd::Test => match rt.block_on(sapiens::health_check(&cfg)) {
                    Ok(msg) => println!("{} {}", "✓".green().bold(), msg),
                    Err(e) => {
                        eprintln!("{} {}", "✗".red().bold(), e);
                        std::process::exit(1);
                    }
                },
                SapiensCmd::Search { query, limit } => {
                    let q = query.join(" ");
                    match rt.block_on(sapiens::search_memories(&cfg, &q, limit)) {
                        Ok(hits) if hits.is_empty() => {
                            println!("{}", "No Sapiens matches.".dimmed())
                        }
                        Ok(hits) => {
                            for h in hits {
                                println!("- {}", h);
                            }
                        }
                        Err(e) => {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        }
                    }
                }
                SapiensCmd::Remember { text } => {
                    let msg = text.join(" ");
                    match rt.block_on(sapiens::propose_memory(&cfg, &msg, None)) {
                        Ok(_) => println!("{} Proposed memory to Sapiens.", "✓".green().bold()),
                        Err(e) => {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        }
                    }
                }
                SapiensCmd::Facts { keys } => {
                    let key_opt = if keys.is_empty() {
                        None
                    } else {
                        Some(keys.as_slice())
                    };
                    match rt.block_on(sapiens::get_canonical_facts(&cfg, key_opt)) {
                        Ok((facts, missing)) => {
                            if facts.is_empty() {
                                println!("{}", "No canonical facts found.".dimmed());
                            } else {
                                for f in facts {
                                    println!(
                                        "- {} = {} (rev {})",
                                        f.key.cyan(),
                                        f.value,
                                        f.revision
                                    );
                                }
                            }
                            if !missing.is_empty() {
                                println!("Missing keys: {}", missing.join(", ").yellow());
                            }
                        }
                        Err(e) => {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        }
                    }
                }
                SapiensCmd::FactSet { key, value } => {
                    let val = value.join(" ");
                    match rt.block_on(sapiens::set_canonical_fact(&cfg, &key, &val)) {
                        Ok(_) => println!("{} Set canonical fact `{}`.", "✓".green().bold(), key),
                        Err(e) => {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        }
                    }
                }
                SapiensCmd::FactDel { key } => {
                    match rt.block_on(sapiens::delete_canonical_fact(&cfg, &key)) {
                        Ok(()) => {
                            println!("{} Deleted canonical fact `{}`.", "✓".green().bold(), key)
                        }
                        Err(e) => {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        }
                    }
                }
            }
        }
        Commands::Config { action } => match action {
            Some(ConfigCmd::Set { key, value }) => {
                let val = value.join(" ");
                let parse_bool = |v: &str| -> Result<bool, String> {
                    match v.trim().to_ascii_lowercase().as_str() {
                        "on" | "true" | "1" | "yes" => Ok(true),
                        "off" | "false" | "0" | "no" => Ok(false),
                        _ => Err(format!("Invalid boolean `{}` (use on|off|true|false)", v)),
                    }
                };
                match key.as_str() {
                    "llm_endpoint" | "endpoint" => {
                        cfg.endpoint = if val == "unset" || val == "default" {
                            "http://localhost:11434/v1".to_string()
                        } else {
                            val
                        };
                    }
                    "llm_model" | "model" => cfg.model = val,
                    "llm_embed_model" | "embed_model" => {
                        cfg.embed_model = if val == "unset" || val == "default" {
                            None
                        } else {
                            Some(val)
                        }
                    }
                    "llm_api_key" | "api_key" => {
                        cfg.api_key = if val == "unset" { None } else { Some(val) }
                    }
                    "storage_db_path" | "db_path" => {
                        cfg.db_path = if val == "default" || val == "unset" {
                            None
                        } else {
                            Some(val)
                        }
                    }
                    "security_redact_secrets" | "redact_secrets" => match parse_bool(&val) {
                        Ok(b) => cfg.redact_secrets = b,
                        Err(e) => {
                            eprintln!("{}", e);
                            std::process::exit(1);
                        }
                    },
                    "sapiens_enabled" => match parse_bool(&val) {
                        Ok(b) => cfg.sapiens_enabled = b,
                        Err(e) => {
                            eprintln!("{}", e);
                            std::process::exit(1);
                        }
                    },
                    "sapiens_auto_sync" => match parse_bool(&val) {
                        Ok(b) => cfg.sapiens_auto_sync = b,
                        Err(e) => {
                            eprintln!("{}", e);
                            std::process::exit(1);
                        }
                    },
                    "sapiens_url" => {
                        cfg.sapiens_url = if val == "unset" { None } else { Some(val) }
                    }
                    "sapiens_scope" => cfg.sapiens_scope = Some(val),
                    "sapiens_token" => {
                        cfg.sapiens_token = if val == "unset" { None } else { Some(val) }
                    }
                    _ => {
                        eprintln!(
                            "Unknown key `{}`. Valid keys: llm_endpoint, llm_model, llm_embed_model, llm_api_key, storage_db_path, security_redact_secrets, sapiens_enabled, sapiens_auto_sync, sapiens_url, sapiens_scope, sapiens_token",
                            key
                        );
                        std::process::exit(1);
                    }
                }
                save_config_to(&home, &cfg).unwrap();
                println!(
                    "Updated `{}` in {}",
                    key,
                    home.join("config.json").display()
                );
            }
            None => {
                println!(
                    "{} {}",
                    "PH Configuration".bright_white().bold(),
                    format!("({})", home.join("config.json").display()).dimmed()
                );
                println!(
                    "\n{} {}",
                    "▸".cyan().bold(),
                    "OpenAI-Compatible LLM".cyan().bold()
                );
                println!(
                    "  {:<25} {}",
                    "llm_endpoint:".bold(),
                    resolve_endpoint(&cfg).bright_white()
                );
                println!("  {:<25} {}", "llm_model:".bold(), cfg.model.bright_white());
                println!(
                    "  {:<25} {}",
                    "llm_embed_model:".bold(),
                    cfg.embed_model
                        .as_deref()
                        .unwrap_or("(same as llm_model)")
                        .dimmed()
                );
                println!(
                    "  {:<25} {}",
                    "llm_api_key:".bold(),
                    if cfg.api_key.is_some() {
                        "saved".green().to_string()
                    } else {
                        "unset".dimmed().to_string()
                    }
                );

                println!(
                    "\n{} {}",
                    "▸".yellow().bold(),
                    "Storage & Security".yellow().bold()
                );
                println!(
                    "  {:<25} {}",
                    "storage_db_path:".bold(),
                    resolve_db_path(&cfg, &home).display().to_string().dimmed()
                );
                println!(
                    "  {:<25} {}",
                    "security_redact_secrets:".bold(),
                    if resolve_redact_secrets(&cfg) {
                        "on".green().to_string()
                    } else {
                        "off".yellow().to_string()
                    }
                );

                println!(
                    "\n{} {}",
                    "▸".magenta().bold(),
                    "Sapiens Remote".magenta().bold()
                );
                println!(
                    "  {:<25} {}",
                    "sapiens_enabled:".bold(),
                    if cfg.sapiens_enabled {
                        "on".green().bold().to_string()
                    } else {
                        "off".yellow().to_string()
                    }
                );
                println!(
                    "  {:<25} {}",
                    "sapiens_auto_sync:".bold(),
                    if cfg.sapiens_auto_sync {
                        "on".green().to_string()
                    } else {
                        "off".yellow().to_string()
                    }
                );
                println!(
                    "  {:<25} {}",
                    "sapiens_url:".bold(),
                    cfg.sapiens_url.as_deref().unwrap_or("unset").bright_white()
                );
                println!(
                    "  {:<25} {}",
                    "sapiens_scope:".bold(),
                    resolve_sapiens_scope(&cfg).dimmed()
                );
            }
        },
        Commands::Status => {
            let db_path = resolve_db_path(&cfg, &home);
            let store = PhStore::open_with_config(&db_path, &cfg).unwrap_or_else(|e| {
                eprintln!("{}", e.red());
                std::process::exit(1);
            });
            let st = store.stats().unwrap();
            println!(
                "{} {}  {}",
                "ph".cyan().bold(),
                format!("v{}", env!("CARGO_PKG_VERSION")).dimmed(),
                format!("({})", db_path.display()).dimmed()
            );

            println!("\n{} {}", "▸".cyan().bold(), "Summary".cyan().bold());
            println!(
                "  {:<22} {}",
                "interactions".bold(),
                st.total_interactions.to_string().bright_white().bold()
            );
            println!(
                "  {:<22} {}",
                "memories".bold(),
                st.total_memories.to_string().green().bold()
            );
            let pending_str = if st.pending_sync > 0 {
                st.pending_sync.to_string().yellow().bold().to_string()
            } else {
                st.pending_sync.to_string().dimmed().to_string()
            };
            println!("  {:<22} {}", "pending_sapiens_sync".bold(), pending_str);
            println!(
                "  {:<22} {}",
                "starred".bold(),
                st.starred.to_string().yellow()
            );
            println!(
                "  {:<22} {}",
                "dropped_captures".bold(),
                st.dropped_captures.to_string().yellow()
            );
            println!(
                "  {:<22} {}",
                "sync_failures".bold(),
                st.sync_failures.to_string().yellow()
            );
            if st.dropped_captures > 0 || st.sync_failures > 0 {
                debug_diag(&format!(
                    "status counters: dropped_captures={} sync_failures={}",
                    st.dropped_captures, st.sync_failures
                ));
            }

            if !st.by_tool.is_empty() {
                println!("\n{} {}", "▸".magenta().bold(), "Tools".magenta().bold());
                let mut tools: Vec<(&String, &usize)> = st.by_tool.iter().collect();
                tools.sort_by(|a, b| b.1.cmp(a.1));
                for (k, v) in tools {
                    println!("  {:<22} {}", k.magenta(), v.to_string().bright_white());
                }
            }
            if !st.by_project.is_empty() {
                let mut projs: Vec<(&String, &usize)> = st.by_project.iter().collect();
                projs.sort_by(|a, b| b.1.cmp(a.1));
                let total_projs = projs.len();
                let show_count = total_projs.min(12);
                println!(
                    "\n{} {} {}",
                    "▸".green().bold(),
                    "Projects".green().bold(),
                    format!("(top {}/{})", show_count, total_projs).dimmed()
                );
                for (k, v) in projs.into_iter().take(12) {
                    println!("  {:<22} {}", k.cyan(), v.to_string().bright_white());
                }
            }
        }
        Commands::Doctor => {
            print_version(&cfg, &home);
            let db_path = resolve_db_path(&cfg, &home);
            match PhStore::open_with_config(&db_path, &cfg) {
                Ok(store) => {
                    let st = store.stats().unwrap();
                    println!(
                        "  {} redb store ok ({} interactions, {} memories)",
                        "✓".green().bold(),
                        st.total_interactions,
                        st.total_memories
                    );
                }
                Err(e) => println!("  {} redb store error: {}", "✗".red().bold(), e),
            }
            if resolve_sapiens_url(&cfg).is_some() {
                let rt = Runtime::new().unwrap();
                match rt.block_on(sapiens::health_check(&cfg)) {
                    Ok(msg) => println!("  {} sapiens: {}", "✓".green().bold(), msg),
                    Err(e) => println!("  {} sapiens: {}", "✗".red().bold(), e),
                }
            } else {
                println!("  {} sapiens: unconfigured (optional)", "·".dimmed());
            }
        }
        Commands::Remote { action } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let rt = Runtime::new().unwrap();
            match action {
                RemoteCmd::Status => {
                    let st = store.stats().unwrap();
                    let unsynced_starred = store
                        .unsynced_starred_interactions(None)
                        .map(|v| v.len())
                        .unwrap_or(0);
                    let sap_state = if let Some(url) = resolve_sapiens_url(&cfg) {
                        match rt.block_on(sapiens::health_check(&cfg)) {
                            Ok(msg) => format!("online ({}, {})", url, msg),
                            Err(e) => format!("offline ({}, {})", url, e),
                        }
                    } else {
                        "disabled/unconfigured".to_string()
                    };
                    println!(
                        "remote (sapiens): {}\npending_memories={}  unsynced_starred_interactions={}",
                        sap_state, st.pending_sync, unsynced_starred
                    );
                }
                RemoteCmd::Push { project, all } => {
                    if resolve_sapiens_url(&cfg).is_none() {
                        eprintln!("Sapiens remote is disabled or unconfigured (`ph sapiens on` / `ph sapiens url <url>`).");
                        std::process::exit(1);
                    }
                    let proj = if all {
                        None
                    } else {
                        Some(project.as_deref().unwrap_or(&current_project))
                    };
                    let mut pushed_memories = 0usize;
                    let pending = store
                        .pending_memories_page(0, usize::MAX)
                        .unwrap_or_else(|e| {
                            eprintln!("{}", e.red());
                            std::process::exit(1);
                        })
                        .items;
                    for m in pending {
                        if let Some(p) = proj {
                            if m.project != p {
                                continue;
                            }
                        }
                        match rt.block_on(sapiens::propose_memory(&cfg, &m.content, Some(&m.scope)))
                        {
                            Ok(_) => {
                                let _ = store.set_memory_sync_status(m.id, "synced");
                                pushed_memories += 1;
                            }
                            Err(e) => record_sync_failure(
                                &store,
                                &format!("sapiens propose_memory for memory #{}", m.id),
                                &e,
                            ),
                        }
                    }
                    let mut pushed_interactions = 0usize;
                    for it in store
                        .unsynced_starred_interactions(proj)
                        .unwrap_or_default()
                    {
                        let summary = format!(
                            "[ph:{} tool={}] {}\n\n{}",
                            it.project,
                            it.tool,
                            truncate(&it.prompt, 300),
                            truncate(&it.response, 400)
                        );
                        match rt.block_on(sapiens::propose_memory(&cfg, &summary, Some("project")))
                        {
                            Ok(_) => {
                                let _ = store.mark_interaction_synced(it.id);
                                pushed_interactions += 1;
                            }
                            Err(e) => record_sync_failure(
                                &store,
                                &format!("sapiens propose_memory for interaction #{}", it.id),
                                &e,
                            ),
                        }
                    }
                    println!(
                        "Remote push to Sapiens complete: memories={} starred_interactions={}",
                        pushed_memories, pushed_interactions
                    );
                }
            }
        }
        Commands::Mcp => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let rt = Runtime::new().unwrap();
            if let Err(e) = rt.block_on(run_mcp_stdio(&store, &cfg, &current_project)) {
                eprintln!("{}", e.red());
                std::process::exit(1);
            }
        }
        Commands::Import {
            tool,
            path,
            dry_run,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            match importer::import_tool(&store, &cfg, &tool, path.as_deref(), dry_run) {
                Ok(st) => println!(
                    "Import ({}) complete: files={} found={} inserted={} duplicates={}",
                    tool, st.files_scanned, st.records_found, st.inserted, st.duplicates
                ),
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
        Commands::Wrap { tool, args } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            match importer::wrap_tool(&store, &cfg, &tool, &args, &cwd) {
                Ok(code) => std::process::exit(code),
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
        Commands::Models => {
            let rt = Runtime::new().unwrap();
            match rt.block_on(ai::list_models(&cfg)) {
                Ok(models) if models.is_empty() => println!("{}", "No models returned.".dimmed()),
                Ok(models) => {
                    for m in models {
                        println!("  {}", m);
                    }
                }
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
        Commands::Analyze { id, save, json } => {
            let db_path = resolve_db_path(&cfg, &home);
            let it = {
                let store = PhStore::open_with_config(&db_path, &cfg).unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
                let Some(it) = store.get_interaction(id).unwrap_or(None) else {
                    eprintln!("Interaction #{} not found.", id);
                    std::process::exit(1);
                };
                it
            };
            let rt = Runtime::new().unwrap();
            match rt.block_on(ai::analyze_interaction(&cfg, &it)) {
                Ok(res) => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
                    } else {
                        println!("{} {}", "Summary:".cyan().bold(), res.summary);
                        if !res.tags.is_empty() {
                            println!("{} {}", "Tags:".magenta().bold(), res.tags.join(", "));
                        }
                        if let Some(cand) = &res.memory_candidate {
                            println!("{} {}", "Memory:".green().bold(), cand);
                        }
                    }
                    if save {
                        if let Some(cand) = res.memory_candidate.filter(|s| !s.trim().is_empty()) {
                            let cand = if resolve_redact_secrets(&cfg) {
                                db::redact_secrets(&cand)
                            } else {
                                cand
                            };
                            let store = PhStore::open_with_config(&db_path, &cfg);
                            let sync_status = if cfg.sapiens_auto_sync
                                && resolve_sapiens_url(&cfg).is_some()
                            {
                                match rt.block_on(sapiens::propose_memory(
                                    &cfg,
                                    &cand,
                                    Some("project"),
                                )) {
                                    Ok(_) => "synced",
                                    Err(e) => {
                                        match &store {
                                            Ok(s) => {
                                                record_sync_failure(s, "sapiens propose_memory", &e)
                                            }
                                            Err(db_err) => debug_diag(&format!(
                                                "sapiens propose_memory failed: {} (db open failed: {})",
                                                e, db_err
                                            )),
                                        }
                                        "pending"
                                    }
                                }
                            } else {
                                "local"
                            };
                            if let Ok(store) = store {
                                let _ = store.add_memory(
                                    &it.project,
                                    "project",
                                    "extracted",
                                    "normal",
                                    &cand,
                                    Some(it.id),
                                    sync_status,
                                );
                            }
                            println!(
                                "{}",
                                format!("Saved candidate memory (sync={}).", sync_status).dimmed()
                            );
                        }
                    }
                }
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
        Commands::EmbedAll {
            project,
            all,
            limit,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let proj = if all {
                None
            } else {
                Some(project.as_deref().unwrap_or(&current_project))
            };
            let items = store.list_recent(limit, proj, None).unwrap_or_default();
            let rt = Runtime::new().unwrap();
            let mut embedded = 0usize;
            for it in items {
                if store.has_embedding(it.id).unwrap_or(false) {
                    continue;
                }
                let text = format!("{}\n{}", it.prompt, it.response);
                match rt.block_on(ai::fetch_embedding(&cfg, &text)) {
                    Ok(vec) => {
                        let _ = store.store_embedding(it.id, &vec);
                        embedded += 1;
                    }
                    Err(e) => {
                        eprintln!("Embedding failed at #{}: {}", it.id, e);
                        break;
                    }
                }
            }
            println!("Embedded {} interactions.", embedded);
        }
        Commands::Sessions {
            limit,
            explicit_limit,
            offset,
            project,
            all,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let proj = if all {
                None
            } else {
                Some(project.as_deref().unwrap_or(&current_project))
            };
            let page = store
                .list_sessions_page(proj, offset, explicit_limit.unwrap_or(limit))
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            print_truncation_notice(&page);
            if page.items.is_empty() {
                println!("{}", "No sessions found.".dimmed());
                return;
            }
            for s in page.items {
                println!(
                    "{} [{} · {} turns] {} {}",
                    s.session_id.cyan().bold(),
                    s.tool.magenta(),
                    s.count,
                    s.project.dimmed(),
                    truncate(&s.latest_prompt, 70)
                );
            }
        }
        Commands::Timeline {
            limit,
            project,
            all,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let proj = if all {
                None
            } else {
                Some(project.as_deref().unwrap_or(&current_project))
            };
            let items = store.list_recent(limit, proj, None).unwrap_or_default();
            if items.is_empty() {
                println!("{}", "No interactions found.".dimmed());
                return;
            }
            for it in items {
                println!(
                    "{} {} [{}] {}",
                    format!("@{}", it.created_at).dimmed(),
                    format!("#{}", it.id).cyan().bold(),
                    it.tool.magenta(),
                    truncate(&it.prompt, 80)
                );
            }
        }
        Commands::Export {
            format,
            limit,
            offset,
            project,
            all,
            out,
        } => {
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            let proj = if all {
                None
            } else {
                Some(project.as_deref().unwrap_or(&current_project))
            };
            let page = store
                .list_recent_page(proj, None, offset, limit)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            print_truncation_notice(&page);
            let items = page.items;
            let rendered = if format.eq_ignore_ascii_case("json") {
                serde_json::to_string_pretty(&items).unwrap_or_default()
            } else {
                let mut md = String::from("# PH Export\n\n");
                for it in items {
                    md.push_str(&format!(
                        "## #{} [{}] {}\n\n**Prompt:**\n{}\n\n**Response:**\n{}\n\n---\n\n",
                        it.id, it.tool, it.project, it.prompt, it.response
                    ));
                }
                md
            };
            if let Some(path) = out {
                if let Err(e) = std::fs::write(&path, &rendered) {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
                println!("Exported to {}", path.display());
            } else {
                print!("{}", rendered);
            }
        }
        Commands::Vacuum => {
            let mut store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            match store.compact() {
                Ok(true) => println!("Compacted redb database."),
                Ok(false) => println!("Database already compact."),
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
        Commands::External(args) => {
            let Some((tool, rest)) = args.split_first() else {
                print_guide();
                return;
            };
            let store = PhStore::open_with_config(&resolve_db_path(&cfg, &home), &cfg)
                .unwrap_or_else(|e| {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                });
            match importer::wrap_tool(&store, &cfg, tool, rest, &cwd) {
                Ok(code) => std::process::exit(code),
                Err(e) => {
                    eprintln!("{}", e.red());
                    std::process::exit(1);
                }
            }
        }
    }
}
