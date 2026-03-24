mod info;
mod meta;
mod verify;

use crate::structs::Command;

pub fn commands() -> Vec<Command> {
    meta::commands()
        .into_iter()
        .chain(info::commands())
        .chain(verify::commands())
        .collect()
}
