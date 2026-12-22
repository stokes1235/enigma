mod handbook;
mod manager;

pub use manager::CollectionManager;

#[cfg(test)]
#[path = "tests/progress.rs"]
mod progress_tests;
