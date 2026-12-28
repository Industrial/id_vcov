#[cfg(test)]
fn t() {
    let a = "}}\"}";
    let b = '}';
    let c = '\'';
    // }
    /* } /* } */ } */
    let d = r#"}"#;
    let e: &'static str = b"}";
    f::<'_>('{');
}
fn live() {}
