fn a() {}

#[cfg(test)]
mod __vlt_tests {
    use super::*;
    #[test]
    fn t() {
        a();
    }
}
fn b() {}
