mod lookup;
mod meta;
mod setup;
mod unverify;
mod verify;

use crate::types::Command;

pub fn commands() -> Vec<Command> {
    meta::commands()
        .into_iter()
        .chain(lookup::commands())
        .chain(setup::commands())
        .chain(unverify::commands())
        .chain(verify::commands())
        .collect()
}
