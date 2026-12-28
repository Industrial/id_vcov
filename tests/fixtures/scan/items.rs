#[cfg(test)]
use std::sync::{Arc, Mutex};
mod outer {
    fn live() {}
    #[cfg(test)]
    const XS: [u8; 2] = [1, 2];
    #[cfg(test)]
    #[derive(Debug)]
    struct Fake {
        a: u8,
    }
}
