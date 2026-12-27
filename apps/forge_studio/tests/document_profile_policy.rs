#[path = "../src/authoring_document_policy.rs"]
#[expect(
    dead_code,
    reason = "Exercise the same policy independently of the WebView."
)]
mod policy;
