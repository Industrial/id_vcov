mod outer {
    pub fn live() {}
    #[cfg(test)]
    mod inner {
        #[cfg(test)]
        fn helper() {}
    }
}
