use {
    sagys::dev::{self, DevOptions},
    std::{path::Path, process::ExitCode},
};

const USAGE: &str = "\
Usage:
  sagys [build]                 Build the site into dist/
  sagys dev [options]           Build, serve and rebuild on every change

Options for dev:
  --drafts                      Publish drafts
  --port <port>                 Port to listen on (default 1111)
  --interface <address>         Address to listen on (default 127.0.0.1)

Run sagys in the directory that holds site.kdl.";

enum Command {
    Build,
    Dev(DevOptions),
    Help,
}

fn parse(arguments: &[String]) -> Result<Command, String> {
    let mut arguments = arguments.iter();
    let command = match arguments.next().map(String::as_str) {
        None | Some("build") => Command::Build,
        Some("dev") => Command::Dev(DevOptions::default()),
        Some("help" | "--help" | "-h") => return Ok(Command::Help),
        Some(other) => return Err(format!("unknown command `{other}`")),
    };
    let Command::Dev(mut options) = command else {
        return match arguments.next() {
            None => Ok(command),
            Some(argument) => Err(format!("`build` takes no arguments, got `{argument}`")),
        };
    };
    while let Some(argument) = arguments.next() {
        let mut value = |name: &str| {
            arguments
                .next()
                .cloned()
                .ok_or_else(|| format!("`{name}` needs a value"))
        };
        match argument.as_str() {
            "--drafts" => options.include_drafts = true,
            "--port" => {
                let port = value("--port")?;
                options.port = port
                    .parse()
                    .map_err(|_| format!("`--port` must be a port number, got `{port}`"))?;
            }
            "--interface" => options.interface = value("--interface")?,
            "--help" | "-h" => return Ok(Command::Help),
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(Command::Dev(options))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match parse(&arguments) {
        Ok(Command::Build) => sagys::build_site(Path::new("."), &sagys::BuildOptions::default())
            .map(|summary| {
                for warning in &summary.warnings {
                    eprintln!("warning: {warning}");
                }
                println!("{summary}");
            }),
        Ok(Command::Dev(options)) => dev::run(Path::new("."), &options),
        Ok(Command::Help) => {
            println!("{USAGE}");
            Ok(())
        }
        Err(message) => {
            eprintln!("sagys: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
