use std::{path::Path, process::ExitCode};

fn main() -> ExitCode {
    match sagys::build_site(Path::new("content"), sagys::default_build_options()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
