use std::{
    any::{Any, TypeId},
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    marker::PhantomData,
    mem,
    rc::Rc,
};

use im::HashMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeStruct};

use crate::gc::AsAny;

/// This struct should remain owned when someone deserializes with cache.
/// It later allows access to the cache.
pub struct SerdeCacheGuard(PhantomData<*mut ()>);

impl Drop for SerdeCacheGuard {
    fn drop(&mut self) {
        MAGIC_DESERIALIZATION_CACHE.with_borrow_mut(|x| {
            assert!(x.is_some());
            *x = None
        })
    }
}
trait Cacheable: 'static + AsAny {
    fn eq(&self, other: &dyn Any) -> bool;
    fn mhash(&self) -> u64;
}

impl<T: Eq + Hash + 'static> Cacheable for T {
    fn eq(&self, other: &dyn Any) -> bool {
        if let Some(x2) = other.downcast_ref::<T>() {
            return self == x2;
        }
        return false;
    }

    fn mhash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
}

#[derive(Clone)]
struct TypePunnedCached {
    ty: TypeId,
    data: Rc<dyn Cacheable>,
}

impl PartialEq for TypePunnedCached {
    fn eq(&self, other: &Self) -> bool {
        self.ty == other.ty && self.data.eq((*other.data.as_ref()).as_any())
    }
}

impl Eq for TypePunnedCached {}

impl Hash for TypePunnedCached {
    fn hash<H: Hasher>(&self, state: &mut H) {
        <u64 as Hash>::hash(&self.data.mhash(), state)
    }
}

struct VisitedCache {
    cache: HashMap<TypePunnedCached, usize>,
    uncache: HashMap<usize, TypePunnedCached>,
}

impl VisitedCache {
    fn get(&self, x: usize) -> Option<&TypePunnedCached> {
        self.uncache.get(&x)
    }

    fn cache<T: Cacheable>(&mut self, data: T) -> (usize, bool) {
        let rc: Rc<dyn Cacheable> = Rc::new(data);
        let tpc = TypePunnedCached {
            ty: TypeId::of::<T>(),
            data: rc.clone(),
        };
        if let Some(x) = self.cache.get(&tpc) {
            return (*x, false);
        }
        let mut newkey = self.cache.len();
        while self.uncache.contains_key(&newkey) {
            newkey += 1;
        }
        self.cache.insert(tpc.clone(), newkey);
        self.uncache.insert(newkey, tpc);
        (newkey, true)
    }

    fn cache_at<T: Cacheable>(&mut self, data: T, newkey: usize) -> bool {
        let rc: Rc<dyn Cacheable> = Rc::new(data);
        let tpc = TypePunnedCached {
            ty: TypeId::of::<T>(),
            data: rc.clone(),
        };
        if self.uncache.contains_key(&newkey) {
            return false;
        }
        self.cache.insert(tpc.clone(), newkey);
        self.uncache.insert(newkey, tpc);
        true
    }

    fn new() -> Self {
        Self {
            cache: HashMap::new(),
            uncache: HashMap::new(),
        }
    }
}

thread_local! {
    static MAGIC_DESERIALIZATION_CACHE: RefCell<Option<VisitedCache>> = RefCell::new(None);
}

impl SerdeCacheGuard {
    /// Creates a new deserialization guard. Panics if one already exists on this thread.
    pub fn new() -> SerdeCacheGuard {
        MAGIC_DESERIALIZATION_CACHE.with_borrow_mut(|x| {
            assert!(x.is_none());
            *x = Some(VisitedCache::new())
        });
        Self(PhantomData)
    }

    /// Unregisters the deserialization guard.
    /// TODO: This is equivalent to the drop implementation. But here, we might want to return the cache?
    pub fn finish(self) {
        let res = MAGIC_DESERIALIZATION_CACHE.with_borrow_mut(|x| {
            let mut other = None;
            mem::swap(x, &mut other);
            other.unwrap()
        });
        mem::forget(self);
        drop(res); // TODO: return res?
    }
}

/// Caches an object. Returns the deduplicated ID.
/// The second component is `true` iff the object was newly added to the cache.
fn cache_cacheable<T: Eq + Hash + Clone + 'static>(t: &T) -> Option<(usize, bool)> {
    MAGIC_DESERIALIZATION_CACHE.with_borrow_mut(|x| {
        let Some(x) = x.as_mut() else { return None };
        Some(x.cache(t.clone()))
    })
}

/// Caches an object. Returns the deduplicated ID.
/// The second component is `true` iff the object was newly added to the cache.
fn cache_cacheable_at<T: Eq + Hash + Clone + 'static>(t: &T, id: usize) -> bool {
    MAGIC_DESERIALIZATION_CACHE.with_borrow_mut(|x| {
        let Some(x) = x.as_mut() else { return true };
        x.cache_at(t.clone(), id)
    })
}


/// Serializes a potentially cached object to a serializer.
pub fn serialize_cached<S: Serializer, T: Eq + Hash + Clone + 'static + Serialize>(
    s: S,
    t: &T,
    t_json: fn(&T, serde_json::value::Serializer) -> Result<serde_json::Value, serde_json::Error>
) -> Result<S::Ok, S::Error> {
    match cache_cacheable::<T>(t) {
        None => t_json(t, serde_json::value::Serializer).unwrap().serialize(s),
        Some((idx, is_new)) => {
            let mut ss = s.serialize_struct("HashConsed", 2)?;
            ss.serialize_field("idx", &idx)?;
            if is_new {
                ss.serialize_field("val", &t_json(t, serde_json::value::Serializer).unwrap())?
            } else {
                ss.serialize_field("val", &()).unwrap();
            }
            ss.end()
        },
    }
}

/// Caches an object. Returns the deduplicated ID.
/// The second component is `true` iff the object was newly added to the cache.
pub fn lookup_cacheable<T: Eq + Hash + Clone + 'static>(key: usize) -> Option<T> {
    MAGIC_DESERIALIZATION_CACHE.with_borrow(|x| {
        let Some(x) = x.as_ref() else { return None };
        let Some(res) = x.get(key) else {
            return None
        };
        res.data
            .as_ref()
            .as_any()
            .downcast_ref::<T>()
            .cloned()
    })
}

/// Foo
pub fn deserialize_cached<'de, D: Deserializer<'de>, T: Eq + Hash + Clone + 'static + Deserialize<'de>>(
    d: D,
    t_json: fn(serde_json::value::Value) -> Result<T, serde_json::Error>
) -> Result<T, D::Error> {
    let has_cache = MAGIC_DESERIALIZATION_CACHE.with_borrow(|x| x.is_some());
    if !has_cache {
        let v = serde_json::Value::deserialize(d)?;
        return Ok(t_json(v).unwrap())
    }
    let mut v = serde_json::Value::deserialize(d)?;
    let v = v.as_object_mut().unwrap();
    assert!(v.contains_key("idx"));
    assert!(v.contains_key("val"));
    assert_eq!(v.len(), 2);
    let idx = v.get("idx").unwrap().as_u64().unwrap() as usize;
    if let Some(data) = lookup_cacheable::<T>(idx) {
        return Ok(data)
    }
    let v = v.get_mut("val").unwrap().take();
    let data = t_json(v).unwrap();
    let res = cache_cacheable_at(&data, idx);
    assert!(res);
    Ok(data)
}
