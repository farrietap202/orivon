use orivon_core::brain;

#[test]
fn claude_not_logged_in_is_explained() {
    // Real output of `claude -p --output-format json` without a login (Claude Code 2.1.345).
    let out = r#"{"duration_api_ms":0,"stop_reason":"stop_sequence","is_error":true,"num_turns":1,"subtype":"success","api_error_status":null,"api_error":"no_credential","result":"Not logged in · Please run /login","type":"result"}"#;
    let msg = brain::cli_json_error(out).expect("error detected");
    assert!(msg.contains("no tiene la sesión iniciada"), "{msg}");
    let err = brain::parse_claude_cli_json(out).unwrap_err().to_string();
    assert!(err.contains("Iniciar sesión en Claude"), "{err}");
}

#[test]
fn successful_claude_output_is_not_an_error() {
    let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"listo","total_cost_usd":0.001}"#;
    assert!(brain::cli_json_error(ok).is_none());
    assert_eq!(brain::parse_claude_cli_json(ok).unwrap().0, "listo");
}

#[test]
fn broken_model_json_still_yields_objects() {
    let raw = r#"{"options":[{"name":"IA diaria","promise":"p","score":85},{"name":"Mundial","promise":"q","score":80},"recommended”:x”} {"],"x":[{"name":"IA diaria","promise":"p"}]}"#;
    let objs: Vec<_> = orivon_core::brain::extract_objects(raw).into_iter().filter(|v| v.get("name").is_some()).collect();
    assert!(objs.len() >= 2, "{objs:?}");
}
