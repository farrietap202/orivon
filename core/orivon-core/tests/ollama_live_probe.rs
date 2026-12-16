//! Opt-in (ORIVON_LIVE=1): with Ollama stopped, ensure_ollama must start it and answer.
#[tokio::test]
async fn ensure_ollama_starts_it() {
    if std::env::var("ORIVON_LIVE").is_err() {
        return;
    }
    let was_up = orivon_core::local_llm::ollama_up().await;
    let ok = orivon_core::local_llm::ensure_ollama().await;
    println!("was_up={was_up} ensure_ok={ok}");
    assert!(ok);
}
