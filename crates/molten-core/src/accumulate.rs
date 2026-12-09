//! Growable collections that validators and builders accept instead of naming `Vec`.

/// A growable collection of `T` whose length can be checked before it grows.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub trait VecSink<T> {
    fn item_count(&self) -> usize;
    fn reserve_items(&mut self, additional: usize);
    fn push_item(&mut self, value: T);
    fn extend_cloned_items(&mut self, incoming: &[T])
    where T: Clone;
    fn extend_items(&mut self, incoming: impl IntoIterator<Item = T>);
}

impl<T> VecSink<T> for alloc::vec::Vec<T> {
    fn item_count(&self) -> usize {
        self.len()
    }

    fn reserve_items(&mut self, additional: usize) {
        self.reserve(additional);
    }

    fn push_item(&mut self, value: T) {
        self.push(value);
    }

    fn extend_cloned_items(&mut self, incoming: &[T])
    where T: Clone {
        self.extend(incoming.iter().cloned());
    }

    fn extend_items(&mut self, incoming: impl IntoIterator<Item = T>) {
        self.extend(incoming);
    }
}
