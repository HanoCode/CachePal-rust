fn main() {
    for call in [
        "TaskService.ListRules",
        "TaskService.RuleStats",
        "TaskService.Overview",
        "TaskService.ProcessDiagnostics",
    ] {
        let env = cachepal_services::dispatch(call, vec![]);
        let s = serde_json::to_string(&env).unwrap();
        println!("{} => {} chars: {}", call, s.len(), &s[..s.len().min(400)]);
    }
}
