use clap::{Parser, Subcommand};
use std::path::PathBuf;
use tracing::{info, error};

mod model;
mod analyzer;
mod database;
mod query;
mod visualization;

use crate::model::CodeGraph;
use crate::analyzer::ProjectAnalyzer;
use crate::database::GraphDatabase;
use crate::query::QueryEngine;

#[derive(Parser)]
#[command(name = "codegraph")]
#[command(about = "CachePal-Rust Code Graph Tool", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
    
    #[arg(long, default_value = ".codegraph")]
    data_dir: PathBuf,
    
    #[arg(long, default_value = "info")]
    log_level: String,
}

#[derive(Subcommand)]
enum Commands {
    /// Analyze project and build code graph
    Analyze {
        #[arg(long, default_value = ".")]
        project_path: PathBuf,
        
        #[arg(long)]
        force: bool,
    },
    
    /// Query the code graph
    Query {
        query: String,
        
        #[arg(long, default_value = "json")]
        format: String,
    },
    
    /// Visualize code graph or specific module
    Visualize {
        #[arg(short, long)]
        module: Option<String>,
        
        #[arg(short, long)]
        output: Option<PathBuf>,
        
        #[arg(long, default_value = "svg")]
        format: String,
    },
    
    /// Report migration status
    Report {
        #[arg(long, default_value = "json")]
        format: String,
        
        #[arg(long)]
        detailed: bool,
    },
    
    /// Recommend tasks for agents
    Recommend {
        #[arg(short, long)]
        agent_type: String,
        
        #[arg(short, long, default_value = "5")]
        limit: usize,
    },
    
    /// Initialize code graph database
    Init {
        #[arg(long)]
        force: bool,
    },
    
    /// Validate code graph consistency
    Validate {
        #[arg(long)]
        strict: bool,
    },
}

fn setup_logging(level: &str) -> anyhow::Result<()> {
    let filter = match level.to_lowercase().as_str() {
        "trace" => tracing::Level::TRACE,
        "debug" => tracing::Level::DEBUG,
        "info" => tracing::Level::INFO,
        "warn" => tracing::Level::WARN,
        "error" => tracing::Level::ERROR,
        _ => tracing::Level::INFO,
    };
    
    tracing_subscriber::fmt()
        .with_max_level(filter)
        .with_target(false)
        .init();
    
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    
    setup_logging(&cli.log_level)?;
    
    info!("Starting CodeGraph tool");
    
    match cli.command {
        Commands::Analyze { project_path, force } => {
            info!("Analyzing project at: {}", project_path.display());
            
            let analyzer = ProjectAnalyzer::new(project_path);
            let graph = analyzer.analyze().await?;
            
            let db = GraphDatabase::new(&cli.data_dir).await?;
            db.save_graph(&graph, force).await?;
            
            info!("Analysis complete. Found {} entities", graph.entities.len());
        }
        
        Commands::Query { query, format } => {
            info!("Executing query: {}", query);
            
            let db = GraphDatabase::new(&cli.data_dir).await?;
            let engine = QueryEngine::new(db);
            let results = engine.execute(&query).await?;
            
            match format.as_str() {
                "json" => {
                    let json = serde_json::to_string_pretty(&results)?;
                    println!("{}", json);
                }
                "csv" => {
                    // TODO: Implement CSV output
                    println!("CSV output not yet implemented");
                }
                _ => {
                    error!("Unsupported format: {}", format);
                    return Err(anyhow::anyhow!("Unsupported format: {}", format));
                }
            }
        }
        
        Commands::Visualize { module, output, format } => {
            info!("Generating visualization");
            
            let db = GraphDatabase::new(&cli.data_dir).await?;
            let graph = db.load_graph().await?;
            
            let visualizer = visualization::GraphVisualizer::new(graph);
            
            let output_path = output.unwrap_or_else(|| {
                let filename = match &module {
                    Some(m) => format!("graph-{}.{}", m, format),
                    None => format!("graph.{}", format),
                };
                PathBuf::from(filename)
            });
            
            if let Some(module_name) = module {
                visualizer.visualize_module(&module_name, &output_path, &format)?;
            } else {
                visualizer.visualize_full(&output_path, &format)?;
            }
            
            info!("Visualization saved to: {}", output_path.display());
        }
        
        Commands::Report { format, detailed } => {
            info!("Generating migration report");
            
            let db = GraphDatabase::new(&cli.data_dir).await?;
            let graph = db.load_graph().await?;
            
            let report = analyzer::MigrationReporter::generate_report(&graph, detailed);
            
            match format.as_str() {
                "json" => {
                    let json = serde_json::to_string_pretty(&report)?;
                    println!("{}", json);
                }
                "markdown" => {
                    println!("{}", report.to_markdown());
                }
                "html" => {
                    // TODO: Implement HTML output
                    println!("HTML output not yet implemented");
                }
                _ => {
                    error!("Unsupported format: {}", format);
                    return Err(anyhow::anyhow!("Unsupported format: {}", format));
                }
            }
        }
        
        Commands::Recommend { agent_type, limit } => {
            info!("Recommending tasks for agent: {}", agent_type);
            
            let db = GraphDatabase::new(&cli.data_dir).await?;
            let graph = db.load_graph().await?;
            
            let recommender = analyzer::TaskRecommender::new(&graph);
            let recommendations = recommender.recommend_for_agent(&agent_type, limit)?;
            
            println!("Recommended tasks for {}:", agent_type);
            for (i, rec) in recommendations.iter().enumerate() {
                println!("{}. {}", i + 1, rec);
            }
        }
        
        Commands::Init { force } => {
            info!("Initializing code graph database");
            
            let db = GraphDatabase::new(&cli.data_dir).await?;
            db.initialize(force).await?;
            
            info!("Database initialized successfully");
        }
        
        Commands::Validate { strict } => {
            info!("Validating code graph");
            
            let db = GraphDatabase::new(&cli.data_dir).await?;
            let graph = db.load_graph().await?;
            
            let validator = analyzer::GraphValidator::new(&graph);
            let result = validator.validate(strict)?;
            
            if result.is_valid() {
                info!("Code graph validation passed");
            } else {
                error!("Code graph validation failed:");
                for issue in result.issues() {
                    error!("  - {}", issue);
                }
                
                if strict {
                    return Err(anyhow::anyhow!("Code graph validation failed"));
                }
            }
        }
    }
    
    info!("CodeGraph tool completed successfully");
    Ok(())
}