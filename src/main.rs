//! The collector for Yori's anonymous usage counts: `collect` takes the
//! app's daily reports, `totals` turns finished days, weeks and months of
//! them into totals.

mod collect;
mod report;
mod store;
mod totals;

use std::process::ExitCode;
use std::sync::Arc;

use jiff::Timestamp;

use crate::store::firestore::Firestore;

const USAGE: &str = "usage: yori-usage <collect|totals>

  collect   take reports on $PORT
  totals    compute, store and print the totals of finished periods that have none";

enum Command {
    Collect,
    Totals,
}

fn main() -> ExitCode {
    let Some(command) = command_from(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("yori-usage: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn command_from(mut arguments: impl Iterator<Item = String>) -> Option<Command> {
    let command = match arguments.next()?.as_str() {
        "collect" => Command::Collect,
        "totals" => Command::Totals,
        _ => return None,
    };
    arguments.next().is_none().then_some(command)
}

fn run(command: Command) -> anyhow::Result<()> {
    let store = Firestore::from_environment()?;
    match command {
        Command::Collect => collect::serve(Arc::new(store)),
        Command::Totals => totals::run(&store, Timestamp::now(), &mut std::io::stdout()),
    }
}
