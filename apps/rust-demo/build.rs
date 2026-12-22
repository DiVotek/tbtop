// Migrations compile into the binary: rebuild when one is added or removed.
fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
