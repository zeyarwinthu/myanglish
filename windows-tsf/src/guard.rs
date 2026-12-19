use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::log;

pub fn guard<T>(entry: &str, on_panic: impl FnOnce() -> T, body: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(value) => value,
        Err(payload) => {
            log::error(&format!("{entry} panicked"), &panic_message(&*payload));
            on_panic()
        }
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> &'static str {
    payload
        .downcast_ref::<&'static str>()
        .copied()
        .unwrap_or("formatted message not logged")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_normal_call_returns_its_value() {
        assert_eq!(guard("test", || -1, || 7), 7);
    }

    #[test]
    fn a_panic_returns_the_fallback() {
        assert_eq!(guard("test", || -1, || panic!("boom")), -1);
    }

    #[test]
    fn only_fixed_panic_messages_are_logged() {
        let fixed = catch_unwind(|| panic!("fixed")).unwrap_err();
        assert_eq!(panic_message(&*fixed), "fixed");
        let typed = "secret";
        let formatted = catch_unwind(|| panic!("{typed}")).unwrap_err();
        assert_eq!(panic_message(&*formatted), "formatted message not logged");
    }
}
