//! The application's models, one per table (as `apps/demo/app/Models`).

mod brand;
mod city;
mod country;
mod post;
mod setting;
mod user;

pub use brand::Brand;
pub use city::City;
pub use country::Country;
pub use post::{Post, PostStatus};
pub use setting::Setting;
pub use user::User;
