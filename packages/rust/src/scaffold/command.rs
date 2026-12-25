//! The `make:tbtop-resource` console command.

use std::path::{Path, PathBuf};

use laravel::console::{Console, clap};
use laravel::str::Str;

use super::inspect::{model_columns, table_columns};
use super::resource::{Resource, add_to_panel};

/// Generate a list, create and edit page for a database table.
///
/// The fields come from the table's columns (run your migrations first); without the table,
/// from the model's struct in src/models.
#[derive(clap::Parser)]
#[command(name = "make:tbtop-resource")]
pub struct MakeResource {
    /// The model, such as `Article` (its table is `articles`).
    model: String,
    /// The table, when it is not the model's plural.
    #[arg(long)]
    table: Option<String>,
    /// The navigation group of the list page.
    #[arg(long)]
    group: Option<String>,
    /// The panel's module directory (with `mod.rs` and its `fn pages()`).
    #[arg(long, default_value = "src/admin")]
    dir: PathBuf,
    /// Leave the list page out of the navigation.
    #[arg(long)]
    no_nav: bool,
    /// Overwrite the pages file when it exists.
    #[arg(long)]
    force: bool,
}

#[laravel::console::command]
impl MakeResource {
    async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
        let model = self.model.studly();
        let table = self.table.clone().unwrap_or_else(|| model.snake().plural());
        let panel = self.dir.join("mod.rs");
        if !panel.is_file() {
            console.error(format!(
                "{} not found: run `tbtop-admin install` first, or pass --dir.",
                panel.display()
            ));
            return Ok(1);
        }
        let connection = laravel::db::default_connection()?;
        let columns = match table_columns(&connection, &table).await? {
            Some(columns) => columns,
            None => match model_columns(Path::new("src/models"), &model) {
                Some(columns) => {
                    console.warn(format!(
                        "No table {table}: the fields come from the {model} struct. Run the \
                         migration and generate again (--force) to match the columns."
                    ));
                    columns
                }
                None => {
                    console.error(format!(
                        "No table {table} and no {model} struct in src/models: migrate first."
                    ));
                    return Ok(1);
                }
            },
        };
        let resource = Resource {
            model,
            table,
            columns,
            group: self.group,
            no_nav: self.no_nav,
        };
        let names = resource.names();
        let file = self.dir.join(format!("{}.rs", names.module));
        write_pages(console, &file, &resource, self.force)?;
        add_pages_to_panel(console, &panel, &resource, &names.module)?;
        console.info(format!("Open {} in the panel.", names.path));
        Ok(0)
    }
}

/// Writes the resource's pages file, keeping an existing one unless `force`.
fn write_pages(
    console: &mut Console,
    file: &Path,
    resource: &Resource,
    force: bool,
) -> laravel::Result<()> {
    if file.exists() && !force {
        console.warn(format!(
            "{} exists; kept it (--force overwrites it).",
            file.display()
        ));
    } else {
        std::fs::write(file, resource.source())?;
        rustfmt(file);
        console.info(format!("Wrote {}.", file.display()));
    }
    Ok(())
}

/// Registers the module and its pages in the panel's `mod.rs`, or says how to by hand.
fn add_pages_to_panel(
    console: &mut Console,
    panel: &Path,
    resource: &Resource,
    module: &str,
) -> laravel::Result<()> {
    let src = std::fs::read_to_string(panel)?;
    match add_to_panel(&src, module, &resource.page_items()) {
        Ok(Some(next)) => {
            std::fs::write(panel, next)?;
            rustfmt(panel);
            console.info(format!("Added the pages to {}.", panel.display()));
        }
        Ok(None) => {}
        Err(why) => {
            console.warn(format!(
                "{why}: add `mod {module};` and {} to the panel's pages by hand.",
                resource.page_items().join(", ")
            ));
        }
    }
    Ok(())
}

/// Formats a written file when `rustfmt` is installed; the code compiles either way.
fn rustfmt(file: &Path) {
    let _ = std::process::Command::new("rustfmt")
        .args(["--edition", "2024"])
        .arg(file)
        .status();
}
