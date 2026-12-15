use std::process::ExitCode;

use melosik::{Backend, Command, USAGE};
use slint::ComponentHandle;

slint::slint! {
    #[edition = "1.19"]
    export component MainWindow inherits Window {
        title: "Melosik";
        // A colour no default style uses: the board test can tell the app from a blank screen.
        background: #008080;
    }
}

fn main() -> ExitCode {
    match melosik::parse_args(std::env::args().skip(1)) {
        Ok(Command::Version) => println!("{}", melosik::version()),
        Ok(Command::Help) => println!("{USAGE}"),
        Ok(Command::Run(backend)) => {
            if let Err(err) = run(backend) {
                eprintln!("melosik: {err}");
                return ExitCode::FAILURE;
            }
        }
        Err(err) => {
            eprintln!("melosik: {err}\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

fn run(backend: Option<Backend>) -> Result<(), slint::PlatformError> {
    let mut selector = slint::BackendSelector::new().renderer_name("software".into());
    if let Some(backend) = backend {
        selector = selector.backend_name(backend.slint_name().into());
    }
    selector.select()?;
    MainWindow::new()?.run()
}
