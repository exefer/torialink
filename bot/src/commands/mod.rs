mod lookup;
mod meta;
mod setup;
mod verify;

use crate::types::Command;

pub fn commands() -> Vec<Command> {
    meta::commands()
        .into_iter()
        .chain(lookup::commands())
        .chain(setup::commands())
        .chain(verify::commands())
        .collect()
}
