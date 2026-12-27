use std::process::ExitCode;

use look::cli::{Cli, Command};

fn main() -> ExitCode {
    let cli = Cli::parse_normalized();

    match run(cli) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("look: {error:#}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    match cli.command {
        Command::Render(args) => look::cli::execute_render(*args).map(|()| ExitCode::SUCCESS),
        Command::Ui(args) => look::cli::execute_ui(args).map(|()| ExitCode::SUCCESS),
        Command::Run(args) => look::cli::execute_job(args).map(|()| ExitCode::SUCCESS),
        Command::Validate(args) => look::cli::execute_validate(args).map(|()| ExitCode::SUCCESS),
        Command::InitConfig(args) => {
            look::cli::execute_init_config(args).map(|()| ExitCode::SUCCESS)
        }
        Command::ConfigSchema(args) => {
            look::cli::execute_config_schema(args).map(|()| ExitCode::SUCCESS)
        }
        Command::DiffConfig(args) => {
            if look::cli::execute_diff_config(args)? {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(1))
            }
        }
        Command::ExplainConfig(args) => {
            look::cli::execute_explain_config(args).map(|()| ExitCode::SUCCESS)
        }
        Command::MergeConfig(args) => {
            look::cli::execute_merge_config(args).map(|()| ExitCode::SUCCESS)
        }
        Command::NormalizeConfig(args) => {
            look::cli::execute_normalize_config(args).map(|()| ExitCode::SUCCESS)
        }
        Command::Inspect(args) => look::cli::execute_inspect(args).map(|()| ExitCode::SUCCESS),
        Command::Doctor(args) => look::cli::execute_doctor(args).map(|()| ExitCode::SUCCESS),
        Command::Capabilities(args) => {
            look::cli::execute_capabilities(args).map(|()| ExitCode::SUCCESS)
        }
        Command::Presets(args) => look::cli::execute_presets(args).map(|()| ExitCode::SUCCESS),
        Command::ListViews(args) => look::cli::execute_list_views(args).map(|()| ExitCode::SUCCESS),
        Command::ListBackgrounds(args) => {
            look::cli::execute_list_backgrounds(args).map(|()| ExitCode::SUCCESS)
        }
        Command::ListLighting(args) => {
            look::cli::execute_list_lighting(args).map(|()| ExitCode::SUCCESS)
        }
        Command::ListMaterials(args) => {
            look::cli::execute_list_materials(args).map(|()| ExitCode::SUCCESS)
        }
        Command::Persist(args) => look::cli::execute_persist(args).map(|()| ExitCode::SUCCESS),
        Command::Sessions(args) => look::cli::execute_sessions(args).map(|()| ExitCode::SUCCESS),
        Command::Close(args) => look::cli::execute_close(args).map(|()| ExitCode::SUCCESS),
        Command::Server(args) => {
            look::cli::execute_server_command(args).map(|()| ExitCode::SUCCESS)
        }
        Command::Serve => look::cli::execute_server_daemon().map(|()| ExitCode::SUCCESS),
    }
}
