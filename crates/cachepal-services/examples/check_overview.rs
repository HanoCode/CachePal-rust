fn main() {
    let env = cachepal_services::dispatch("TaskService.Overview", vec![]);
    let s = serde_json::to_string_pretty(&env).unwrap();
    println!("{}", s);
}
