//! `make:tbtop-resource`: writes a list, create and edit page over a database table into the
//! app (`src/admin/<table>.rs`) and adds them to the panel's page list. The pages are plain
//! code on [`SqlDriver`](crate::server::SqlDriver), the app's to change afterwards.

mod command;
mod inspect;
mod resource;

pub use command::MakeResource;
pub use resource::{Column, Foreign, Kind, Resource};

#[cfg(test)]
mod tests;
