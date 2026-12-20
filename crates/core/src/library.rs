use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::bead::{Bead, catalog, find_in_catalog};
use crate::pattern::Usage;
use crate::project::{FileError, write_atomically};
use crate::weave::DELICA_11;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    edited: BTreeMap<String, Bead>,
    removed: BTreeSet<String>,
    stock: BTreeMap<String, f32>,
    collections: Vec<Collection>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    pub name: String,
    pub codes: BTreeSet<String>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LibraryError {
    #[error("the reference needs a code")]
    EmptyCode,
    #[error("the reference {0} already exists")]
    DuplicateCode(String),
    #[error("the collection needs a name")]
    EmptyName,
    #[error("the collection {0} already exists")]
    DuplicateName(String),
}

impl Library {
    pub fn load(path: &Path) -> Result<Self, FileError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    pub fn save(&self, path: &Path) -> Result<(), FileError> {
        write_atomically(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn beads(&self) -> Vec<Bead> {
        let from_catalog = catalog()
            .iter()
            .filter(|bead| !self.removed.contains(&bead.code))
            .map(|bead| self.edited.get(&bead.code).unwrap_or(bead).clone());
        let added = self
            .edited
            .values()
            .filter(|bead| find_in_catalog(&bead.code).is_none())
            .cloned();
        from_catalog.chain(added).collect()
    }

    pub fn find(&self, code: &str) -> Option<&Bead> {
        if self.removed.contains(code) {
            return None;
        }
        self.edited.get(code).or_else(|| find_in_catalog(code))
    }

    pub fn is_custom(&self, code: &str) -> bool {
        find_in_catalog(code).is_none() && self.edited.contains_key(code)
    }

    pub fn is_edited(&self, code: &str) -> bool {
        self.edited.contains_key(code)
    }

    pub fn add(&mut self, mut bead: Bead) -> Result<(), LibraryError> {
        bead.code = bead.code.trim().to_owned();
        if bead.code.is_empty() {
            return Err(LibraryError::EmptyCode);
        }
        if self.find(&bead.code).is_some() {
            return Err(LibraryError::DuplicateCode(bead.code));
        }
        self.removed.remove(&bead.code);
        self.edited.insert(bead.code.clone(), bead);
        Ok(())
    }

    pub fn edit(&mut self, bead: Bead) {
        if find_in_catalog(&bead.code) == Some(&bead) {
            self.edited.remove(&bead.code);
        } else {
            self.edited.insert(bead.code.clone(), bead);
        }
    }

    pub fn remove(&mut self, code: &str) {
        self.edited.remove(code);
        self.stock.remove(code);
        for collection in &mut self.collections {
            collection.codes.remove(code);
        }
        if find_in_catalog(code).is_some() {
            self.removed.insert(code.to_owned());
        }
    }

    pub fn removed_count(&self) -> usize {
        self.removed.len()
    }

    pub fn restore_removed(&mut self) {
        self.removed.clear();
    }

    pub fn stock_grams(&self, code: &str) -> Option<f32> {
        self.stock.get(code).copied()
    }

    pub fn set_stock(&mut self, code: &str, grams: Option<f32>) {
        match grams.filter(|grams| grams.is_finite()) {
            Some(grams) => {
                self.stock.insert(code.to_owned(), grams.max(0.0));
            }
            None => {
                self.stock.remove(code);
            }
        }
    }

    pub fn owned(&self) -> Vec<Bead> {
        self.stock
            .keys()
            .filter_map(|code| self.find(code).cloned())
            .collect()
    }

    pub fn missing_beads(&self, code: &str, usage: &Usage) -> usize {
        let owned = self
            .stock_grams(code)
            .map_or(0.0, |grams| grams * DELICA_11.beads_per_gram);
        usage.count.saturating_sub(owned.round() as usize)
    }

    pub fn collections(&self) -> &[Collection] {
        &self.collections
    }

    pub fn create_collection(&mut self, name: &str) -> Result<usize, LibraryError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(LibraryError::EmptyName);
        }
        if self
            .collections
            .iter()
            .any(|collection| collection.name == name)
        {
            return Err(LibraryError::DuplicateName(name.to_owned()));
        }
        self.collections.push(Collection {
            name: name.to_owned(),
            codes: BTreeSet::new(),
        });
        Ok(self.collections.len() - 1)
    }

    pub fn delete_collection(&mut self, position: usize) {
        if position < self.collections.len() {
            self.collections.remove(position);
        }
    }

    pub fn toggle_in_collection(&mut self, position: usize, code: &str) {
        if let Some(collection) = self.collections.get_mut(position)
            && !collection.codes.remove(code)
        {
            collection.codes.insert(code.to_owned());
        }
    }

    pub fn collection_beads(&self, position: usize) -> Vec<Bead> {
        self.collections
            .get(position)
            .into_iter()
            .flat_map(|collection| &collection.codes)
            .filter_map(|code| self.find(code).cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb;

    fn custom(code: &str) -> Bead {
        Bead {
            code: code.to_owned(),
            name: "Perle du marché".to_owned(),
            color: Rgb::new(12, 34, 56),
            discontinued: false,
        }
    }

    #[test]
    fn custom_references_can_be_added_edited_and_removed() {
        let mut library = Library::default();
        library.add(custom(" MAR-1 ")).unwrap();
        assert!(library.is_custom("MAR-1"));
        assert_eq!(library.beads().len(), catalog().len() + 1);
        assert_eq!(
            library.add(custom("MAR-1")),
            Err(LibraryError::DuplicateCode("MAR-1".to_owned()))
        );
        assert_eq!(library.add(custom("  ")), Err(LibraryError::EmptyCode));
        library.remove("MAR-1");
        assert!(library.find("MAR-1").is_none());
    }

    #[test]
    fn catalog_references_can_be_recolored_then_restored() {
        let mut library = Library::default();
        let original = find_in_catalog("DB0010").unwrap().clone();
        let mut recolored = original.clone();
        recolored.color = Rgb::new(1, 2, 3);
        library.edit(recolored.clone());
        assert_eq!(library.find("DB0010"), Some(&recolored));
        assert_eq!(library.beads().len(), catalog().len());
        library.edit(original);
        assert!(!library.is_edited("DB0010"));
    }

    #[test]
    fn removing_a_reference_also_clears_stock_and_collections() {
        let mut library = Library::default();
        let position = library.create_collection("Broches").unwrap();
        library.toggle_in_collection(position, "DB0010");
        library.set_stock("DB0010", Some(7.2));
        library.remove("DB0010");
        assert!(library.owned().is_empty());
        assert!(library.collection_beads(position).is_empty());
        assert_eq!(library.removed_count(), 1);
        library.restore_removed();
        assert!(library.find("DB0010").is_some());
    }

    #[test]
    fn missing_quantity_compares_stock_and_need() {
        let mut library = Library::default();
        let usage = Usage {
            slot: 0,
            count: 500,
        };
        assert_eq!(library.missing_beads("DB0010", &usage), 500);
        library.set_stock("DB0010", Some(2.0));
        assert_eq!(library.missing_beads("DB0010", &usage), 114);
        library.set_stock("DB0010", Some(10.0));
        assert_eq!(library.missing_beads("DB0010", &usage), 0);
        library.set_stock("DB0010", Some(f32::NAN));
        assert_eq!(library.stock_grams("DB0010"), None);
    }

    #[test]
    fn collections_need_a_unique_name() {
        let mut library = Library::default();
        library.create_collection("Mariage").unwrap();
        assert!(library.create_collection(" Mariage ").is_err());
        assert!(library.create_collection("").is_err());
        library.delete_collection(0);
        library.delete_collection(7);
        assert!(library.collections().is_empty());
    }

    #[test]
    fn library_survives_a_save_and_reload() {
        let folder = std::env::temp_dir().join(format!("perlune-library-{}", std::process::id()));
        let path = folder.join("library.json");
        assert_eq!(Library::load(&path).unwrap(), Library::default());
        let mut library = Library::default();
        library.add(custom("MAR-2")).unwrap();
        library.set_stock("DB0200", Some(5.0));
        library.save(&path).unwrap();
        assert_eq!(Library::load(&path).unwrap(), library);
        std::fs::write(&path, "{ broken").unwrap();
        assert!(Library::load(&path).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
