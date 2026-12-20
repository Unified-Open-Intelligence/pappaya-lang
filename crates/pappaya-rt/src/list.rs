use std::mem::{ManuallyDrop, take};
use std::ops::{Deref, DerefMut};

pub struct List<T>(ManuallyDrop<Vec<T>>);

impl<T> Unpin for List<T> {}

impl<T> List<T> {
    pub fn new() -> List<T> {
        List(ManuallyDrop::new(Vec::new()))
    }
}

impl<T> Default for List<T> {
    fn default() -> List<T> {
        List::new()
    }
}

impl<T> From<Vec<T>> for List<T> {
    fn from(items: Vec<T>) -> List<T> {
        List(ManuallyDrop::new(items))
    }
}

impl<T> FromIterator<T> for List<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> List<T> {
        List::from(items.into_iter().collect::<Vec<T>>())
    }
}

impl<T> Deref for List<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T> DerefMut for List<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.0
    }
}

impl<T> Drop for List<T> {
    #[inline(never)]
    fn drop(&mut self) {
        drop(take(&mut *self.0));
    }
}

impl<T: Clone> Clone for List<T> {
    #[inline(never)]
    fn clone(&self) -> List<T> {
        List::from(Vec::clone(&self.0))
    }
}

impl<T: PartialEq> PartialEq for List<T> {
    #[inline(never)]
    fn eq(&self, other: &List<T>) -> bool {
        self.0[..] == other.0[..]
    }
}

impl<T> IntoIterator for List<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(mut self) -> std::vec::IntoIter<T> {
        take(&mut *self.0).into_iter()
    }
}
