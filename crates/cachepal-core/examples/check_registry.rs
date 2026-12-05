fn main() {
    let r = cachepal_core::rule::builtin_registry();
    println!("RUST_BUILTIN_RULES={}", r.rules.len());
    for x in r.rules.iter().take(5) {
        println!("  {}", x.id);
    }
}
