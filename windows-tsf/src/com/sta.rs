use std::ops::Deref;

pub struct Sta<T>(T);

impl<T> Sta<T> {
    pub fn new(value: T) -> Sta<T> {
        Sta(value)
    }
}

impl<T> Deref for Sta<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

// SAFETY: an Sta is only a field of this DLL's COM objects, which are built with
// `Agile = false` and registered with ThreadingModel Apartment. COM runs their methods on the
// thread that created them (other apartments reach them through proxies), and TSF calls a
// text service only on its UI thread, so the value is never used or dropped on two threads.
unsafe impl<T> Send for Sta<T> {}

// SAFETY: as for Send: every access happens on the thread that created the object.
unsafe impl<T> Sync for Sta<T> {}
