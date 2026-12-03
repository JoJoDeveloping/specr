use std::fmt::{Debug, Formatter, Error};
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::*;

impl<T> Debug for GcCow<T> where T: Debug + GcCompat + Clone {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result<(), Error> {
        self.call_ref_unchecked(|x| x.fmt(f))
    }
}

impl<T> Hash for GcCow<T> where T: GcCompat + Clone + Hash {
    fn hash<H>(&self, state: &mut H) where H: Hasher {
        // We cache the hash. This allows us to quickly compute the hash of highly "shared" structures.

        // This only makes sense if the data at `T` is immutable. This is generally true, and consumers of
        // `Hash`able values assume this.
        let data = self.call_ref_unchecked_with_hash(|x, hc| match hc.get() {
            Some(data) => data,
            None => {
                let mut hasher = DefaultHasher::new();
                x.hash(&mut hasher);
                let res = hasher.finish();
                hc.set(Some(res));
                res
            }
        });
        data.hash(state)
    }
}

impl<T> PartialEq for GcCow<T> where T: GcCompat + PartialEq + Clone {
    fn eq(&self, other: &Self) -> bool {
        // We short-circuit equality. This allows us to quickly compare equality of highly shared structures.

        // This assumes (for correctness, not for soundness) that the `Eq` implementation on `T` is reflexive, 
        // which is one of the guarantees implementors of `PartialEq` should provide.
        // The implementation itself preserves that guarantee.

        // Due to the `Hash` implementation above, we also preserve the `Eq`-`Hash` contract.
        if self.index() == other.index() {
            return true;
        }
        self.call_ref1_unchecked(*other, |x, y| x == y)
    }
}

impl<T> Eq for GcCow<T> where T: GcCompat + Eq + Clone {}

impl<T> Default for GcCow<T> where T: Default + GcCompat {
    fn default() -> Self {
        Self::new(T::default())
    }
}


impl<T> PartialOrd for GcCow<T> where T: GcCompat + PartialOrd + Clone {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.call_ref1_unchecked(*other, |x, y| x.partial_cmp(y))
    }
}

impl<T> Ord for GcCow<T> where T: GcCompat + Ord + Clone {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.call_ref1_unchecked(*other, |x, y| x.cmp(y))
    }
}
