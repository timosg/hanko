//! Everything hanko does, without a UI: the `hanko` CLI and the desktop app are two
//! front ends on [`Hanko`].

pub mod checks;
pub mod cliscope;
pub mod companions;
pub mod forge;
pub mod fsutil;
pub mod gh;
pub mod gitconfig;
pub mod glab;
pub mod instance;
pub mod keychain;
pub mod native;
pub mod paths;
pub mod proc;
pub mod profiles;
pub mod reuse;
pub mod setup;
pub mod ssh;
pub mod uninstall;
pub mod update;

mod hanko;

pub use hanko::*;
