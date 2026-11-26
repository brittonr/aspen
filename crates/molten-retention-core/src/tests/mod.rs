//! Kernel checks driven without a filesystem, through an in-memory [`crate::port::Store`].

mod holds;
mod lexicon;
mod peer;
mod review;
mod screen;
mod sweep;

/// An in-memory artifact store keyed by directory and canonical reference.
#[derive(Default)]
pub(crate) struct MemoryStore {
    values: std::collections::BTreeMap<(crate::port::Directory, String), molten_preserves_core::model::PackedValue>,
}

impl MemoryStore {
    /// Stores `value` under its canonical reference and returns that reference.
    pub(crate) fn insert(
        &mut self,
        directory: crate::port::Directory,
        value: &molten_preserves_core::model::PackedValue,
    ) -> String {
        let reference = molten_preserves_core::build::canonical_hash(value);
        self.values.insert((directory, reference.clone()), value.clone());
        reference
    }

    /// Stores `value` under an arbitrary key, as a tampered or misfiled artifact would be.
    pub(crate) fn insert_as(
        &mut self,
        directory: crate::port::Directory,
        reference: &str,
        value: &molten_preserves_core::model::PackedValue,
    ) {
        self.values.insert((directory, reference.to_string()), value.clone());
    }

    pub(crate) fn remove(&mut self, directory: crate::port::Directory, reference: &str) {
        self.values.remove(&(directory, reference.to_string()));
    }
}

impl crate::port::Store for MemoryStore {
    type Error = String;
    type Entry = (crate::port::Directory, String);

    fn read_value(
        &self,
        directory: crate::port::Directory,
        reference: &str,
    ) -> Result<molten_preserves_core::model::PackedValue, String> {
        self.values
            .get(&(directory, reference.to_string()))
            .cloned()
            .ok_or_else(|| format!("io error: missing {}/{reference}", directory.as_str()))
    }

    fn list_entries(&self, directory: crate::port::Directory) -> Result<Vec<Self::Entry>, String> {
        Ok(self.values.keys().filter(|(stored, _)| *stored == directory).cloned().collect())
    }

    fn read_entry(&self, entry: &Self::Entry) -> Result<molten_preserves_core::model::PackedValue, String> {
        self.read_value(entry.0, &entry.1)
    }
}

/// A deterministic canonical reference for `label`.
pub(crate) fn token(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record("retention-test-ref", vec![
        molten_preserves_core::build::string(label),
    ]))
}
