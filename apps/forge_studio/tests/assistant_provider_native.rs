#![cfg(not(target_arch = "wasm32"))]
use forge_project::assistant::provider::ApiKind;
use forge_studio_frontend::assistant_provider_native::NativeProvider;

#[test]
fn native_inventory_rejects_injected_destination_key_unknown_profile_and_stale_test() {
    use forge_studio_frontend::assistant_profiles_native::{self, ProfileRequest};
    for request in [
        r#"{"action":"test","id":"Local","revision":1,"destination":"http://127.0.0.1:9/v1"}"#,
        r#"{"action":"test","id":"Local","revision":1,"api_key_environment":"OTHER_SECRET"}"#,
        r#"{"action":"activate","id":"Local","profile":{"base_url":"http://127.0.0.1:9/v1"}}"#,
        r#"{"action":"test_local","name":"Local","base_url":"http://127.0.0.1:9/v1","model":"m","revision":1,"api_key_environment":"OTHER_SECRET"}"#,
    ] {
        assert!(serde_json::from_str::<ProfileRequest>(request).is_err());
    }
    assert!(
        serde_json::from_str::<ProfileRequest>(r#"{"action":"test","id":"Local","revision":1}"#)
            .is_ok()
    );
    let root = std::env::temp_dir().join(format!(
        "forge-ia15-inventory-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let inventory = root.join("inventory.json");
    let directory = root.join("profiles");
    let document = r#"{"schema_version":1,"profiles":[{"name":"Local","configuration":{
      "base_url":"http://127.0.0.1:8080/v1","model":"model-a","api_kind":"chat_completions",
      "enable_reasoning":false,"api_key_environment":"SYNTHETIC_PRIVATE_KEY_REFERENCE",
      "limits":{"maximum_attempts":1,"maximum_input_tokens":1024,"maximum_output_tokens":512,
      "maximum_micro_usd":0,"prices":{"input_per_million":0,"output_per_million":0}}}}]}"#;
    std::fs::write(&inventory, document).unwrap();
    let (profiles, active, original) =
        assistant_profiles_native::candidates(&inventory, &directory, None).unwrap();
    assert!(assistant_profiles_native::resolve_candidate(&profiles, "Unknown").is_err());
    let selected = assistant_profiles_native::resolve_candidate(&profiles, "Local").unwrap();
    assert_eq!(selected.configuration.base_url, "http://127.0.0.1:8080/v1");
    let public =
        assistant_profiles_native::public_inventory(&profiles, active.as_deref()).to_string();
    assert!(!public.contains("SYNTHETIC_PRIVATE_KEY_REFERENCE"));
    assert!(!public.contains("api_key_environment"));
    std::fs::write(&inventory, document.replace("model-a", "model-b")).unwrap();
    let (_, _, changed) =
        assistant_profiles_native::candidates(&inventory, &directory, None).unwrap();
    assert!(
        assistant_profiles_native::verify_tested("Local", &changed, "Local", &original).is_err()
    );
    assert!(assistant_profiles_native::verify_listed(1, &changed, 1, &original).is_err());
    assert!(assistant_profiles_native::verify_listed(2, &original, 1, &original).is_err());
    assert!(assistant_profiles_native::verify_listed(1, &original, 1, &original).is_ok());
    assert!(
        assistant_profiles_native::verify_tested("Unknown", &original, "Local", &original).is_err()
    );
    assert!(
        assistant_profiles_native::verify_tested("Local", &original, "Local", &original).is_ok()
    );
    assert!(!directory.exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn profiles_preserve_file_and_legacy_settings_across_refusal_and_interruption() {
    use forge_studio_frontend::assistant_profiles_native::{self, ProviderProfile};
    let (legacy, candidate) = sample_configurations();
    let root = std::env::temp_dir().join(format!(
        "forge-ia15-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let directory = root.join("profiles");
    let new = ProviderProfile {
        name: "Nouveau".into(),
        configuration: candidate,
    };
    assert!(
        assistant_profiles_native::activate(
            &directory,
            Some(legacy.clone()),
            new.clone(),
            |config| {
                assert!(config.api_key_environment.is_none());
                Err("Refus simulé".into())
            }
        )
        .is_err()
    );
    assert!(!directory.exists());
    assistant_profiles_native::activate(&directory, Some(legacy.clone()), new.clone(), |_| Ok(()))
        .unwrap();
    let saved = std::fs::read(directory.join("authoring.json")).unwrap();
    let (profiles, _) = assistant_profiles_native::read(&directory, None).unwrap();
    let profiles = profiles.unwrap();
    assert_eq!(profiles.active, "Nouveau");
    let old = profiles
        .profiles
        .iter()
        .find(|p| p.name == "Profil initial")
        .unwrap()
        .clone();
    assert_eq!(
        old.configuration.api_key_environment.as_deref(),
        Some("OLD_TEST_KEY")
    );
    assert!(
        assistant_profiles_native::activate(&directory, None, old.clone(), |_| Err(
            "Interrompu".into()
        ))
        .is_err()
    );
    assert_eq!(
        std::fs::read(directory.join("authoring.json")).unwrap(),
        saved
    );
    std::fs::write(directory.join("authoring.pending"), b"interrupted sentinel").unwrap();
    assert!(
        assistant_profiles_native::activate(&directory, None, old.clone(), |_| Ok(())).is_err()
    );
    assert_eq!(
        std::fs::read(directory.join("authoring.json")).unwrap(),
        saved
    );
    assert_eq!(
        assistant_profiles_native::read(&directory, None)
            .unwrap()
            .0
            .unwrap()
            .active,
        "Nouveau"
    );
    assert!(assistant_profiles_native::has_interrupted(&directory).unwrap());
    assistant_profiles_native::discard_interrupted(&directory).unwrap();
    assert!(!assistant_profiles_native::has_interrupted(&directory).unwrap());
    assistant_profiles_native::activate(&directory, None, old, |_| Ok(())).unwrap();
    let restored = assistant_profiles_native::read(&directory, None)
        .unwrap()
        .0
        .unwrap();
    assert_eq!(restored.active, "Profil initial");
    assert_eq!(
        restored
            .profiles
            .iter()
            .find(|p| p.name == restored.active)
            .unwrap()
            .configuration
            .model,
        "old-model"
    );
    drop(restored);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn candidate_refusal_never_inherits_previous_key_and_previous_provider_still_works() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
        time::Duration,
    };

    fn serve(
        status: &'static str,
        body: &'static str,
        expected_auth: Option<&'static str>,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") && request.len() < 16384 {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let request = String::from_utf8(request).unwrap().to_ascii_lowercase();
            assert!(request.starts_with("get /v1/models http/1.1\r\n"));
            let authorization = request
                .lines()
                .find(|line| line.starts_with("authorization:"));
            assert_eq!(authorization, expected_auth);
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        (base, handle)
    }

    let (old_url, old_server) = serve(
        "200 OK",
        r#"{"data":[{"id":"old-model"}]}"#,
        Some("authorization: bearer old-sentinel"),
    );
    let old = NativeProvider::new(
        &old_url,
        "old-model",
        ApiKind::ChatCompletions,
        Some("old-sentinel".into()),
    )
    .unwrap();
    let (new_url, new_server) = serve("401 Unauthorized", r#"{"error":"rejected"}"#, None);
    let candidate = NativeProvider::new(&new_url, "new-model", ApiKind::Responses, None).unwrap();
    assert!(candidate.test_connection().is_err());
    assert!(old.test_connection().is_ok());
    new_server.join().unwrap();
    old_server.join().unwrap();
}

#[test]
fn connection_discovery_sends_only_a_get_and_redacts_error_bodies() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
        time::Duration,
    };

    for (status, body, expected) in [
        ("200 OK", r#"{"data":[{"id":"test-model"}]}"#, true),
        ("200 OK", r#"{"data":[{"id":"other-model"}]}"#, false),
        (
            "401 Unauthorized",
            r#"{"error":{"message":"PRIVATE_TEST_MARKER"}}"#,
            false,
        ),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") && request.len() < 16384 {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let request = String::from_utf8(request).unwrap();
            assert!(request.starts_with("GET /v1/models HTTP/1.1\r\n"));
            assert!(!request.to_ascii_lowercase().contains("content-length:"));
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains("authorization: bearer synthetic-test-key")
            );
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let provider = NativeProvider::new(
            &format!("http://{address}/v1"),
            "test-model",
            ApiKind::ChatCompletions,
            Some("synthetic-test-key".into()),
        )
        .unwrap();
        let result = provider.test_connection();
        assert_eq!(result.is_ok(), expected);
        if let Err(message) = result {
            assert!(!message.contains("PRIVATE_TEST_MARKER"));
            assert!(!message.contains("synthetic-test-key"));
        }
        server.join().unwrap();
    }
}

#[test]
fn native_configuration_rejects_credential_urls_plain_remote_http_and_invalid_schemes() {
    for base in [
        "http://example.test/v1",
        "file:///v1",
        "https://user:secret@example.test/v1",
        "https://example.test/v1?key=secret",
        "https://example.test/v1#fragment",
        "http://127.0.0.1:8080/not-an-api",
    ] {
        assert!(NativeProvider::new(base, "test-model", ApiKind::ChatCompletions, None).is_err());
    }
    assert!(
        NativeProvider::new(
            "http://127.0.0.1:8080/v1",
            "test-model",
            ApiKind::ChatCompletions,
            None
        )
        .is_ok()
    );
    assert!(
        NativeProvider::new(
            "https://api.openai.com/v1",
            "test-model",
            ApiKind::Responses,
            None
        )
        .is_ok()
    );
}

#[test]
#[ignore = "Requires an explicitly configured local provider; sends only a synthetic zone name"]
fn configured_local_provider_generates_a_plan_that_uses_the_real_governed_transaction() {
    use forge_core::{CommandId, Vec3};
    use forge_project::{
        assistant::{
            self,
            jobs::{JobJournal, JobLimits, JobState, TokenPrices},
            provider::ProviderRequest,
            selection::{Region, Selection, SelectionScope},
        },
        audit::AuditStamp,
        authoring::new_terrain,
        zone_authoring::session::ZoneEditSession,
    };
    use forge_studio_frontend::assistant_job_native::StoredJob;
    let base =
        std::env::var("OPENRPG_GATE6_TEST_PROVIDER_URL").expect("explicit test provider URL");
    let model =
        std::env::var("OPENRPG_GATE6_TEST_PROVIDER_MODEL").expect("explicit test provider model");
    let provider = NativeProvider::new(&base, &model, ApiKind::ChatCompletions, None).unwrap();
    let mut session = ZoneEditSession::from_initial_terrain(
        new_terrain("live-provider-smoke", "zone", "Synthetic zone").unwrap(),
    )
    .unwrap();
    let scope = SelectionScope::new(
        session.head(),
        &Selection {
            zone_properties: true,
            ..Selection::default()
        },
        Region {
            minimum: Vec3::new(-10.0, -10.0, -10.0),
            maximum: Vec3::new(10.0, 10.0, 10.0),
        },
    )
    .unwrap();
    let request = ProviderRequest::new(ApiKind::ChatCompletions, provider.destination(), &model, "Rename the zone to Local provider smoke. Do not change elevation or anything else. Use exactly one rename_zone operation.", scope.context(), 2048).unwrap();
    let request = request.with_local_reasoning().unwrap();
    let approval = request
        .approve_outbound(request.content_hash().unwrap())
        .unwrap();
    let job_id = CommandId::deterministic("live-provider-smoke/rename");
    let root = std::env::temp_dir().join(format!("forge-live-provider-job-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let journal = JobJournal::new(
        job_id,
        &request,
        JobLimits {
            maximum_attempts: 1,
            maximum_input_tokens: 100_000,
            maximum_output_tokens: 2048,
            maximum_micro_usd: 0,
            prices: TokenPrices {
                input_per_million: 0,
                output_per_million: 0,
            },
        },
    )
    .unwrap();
    let mut stored = StoredJob::create(&root, journal).unwrap();
    let attempt = stored.begin(&request, &approval).unwrap();
    let result = provider.generate(&request, &approval).unwrap();
    stored.stage(attempt, result.clone()).unwrap();
    drop(stored);
    let mut stored = StoredJob::open(&root, job_id).unwrap();
    assert_eq!(stored.snapshot().unwrap().state, JobState::Staged);
    let result = stored.snapshot().unwrap().result.unwrap();
    let command = result
        .proposal
        .compile(session.head(), &scope, job_id)
        .unwrap();
    let review = assistant::prepare(
        &session,
        &command,
        scope.policy(),
        AuditStamp::ai(&result.model, "2026-10-22T14:00:00Z").unwrap(),
    )
    .unwrap();
    assert_eq!(review.changes().len(), 1);
    assert_eq!(review.changes()[0].path, "/corrections/name");
    let approval = review.approve(review.content_hash().unwrap()).unwrap();
    let receipt = assistant::apply(&mut session, scope.policy(), &review, &approval).unwrap();
    stored
        .acknowledge_applied(receipt.request.command_id, receipt.resulting_hash)
        .unwrap();
    assert_eq!(stored.snapshot().unwrap().state, JobState::Applied);
    let reopened = ZoneEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    assert_eq!(
        reopened.head().effective().unwrap().0.name,
        "Local provider smoke"
    );
    println!(
        "{}",
        serde_json::json!({"provider":base,"model":result.model,"response_id":result.response_id,"usage":result.usage,"proposal":result.proposal,"resulting_hash":reopened.head().content_hash().unwrap()})
    );
    drop(stored);
    assert_eq!(root.parent().unwrap(), std::env::temp_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn previous_v1_assistant_settings_can_be_reparsed_after_invalid_candidate_without_network() {
    use forge_studio_frontend::launch_configuration::AssistantConfiguration;

    let previous = r#"{
        "base_url":"http://127.0.0.1:8080/v1",
        "model":"old-model",
        "api_kind":"chat_completions",
        "enable_reasoning":false,
        "api_key_environment":"FORGE_TEST_OLD_KEY",
        "limits":{"maximum_attempts":2,"maximum_input_tokens":1024,
            "maximum_output_tokens":512,"maximum_micro_usd":0,
            "prices":{"input_per_million":0,"output_per_million":0}}
    }"#;
    let read = || serde_json::from_str::<AssistantConfiguration>(previous).unwrap();
    let old = read();
    assert_eq!(
        old.api_key_environment.as_deref(),
        Some("FORGE_TEST_OLD_KEY")
    );
    let provider = NativeProvider::new(&old.base_url, &old.model, old.api_kind, None).unwrap();
    assert!(
        NativeProvider::new(
            "http://example.test/v1",
            "new-model",
            ApiKind::Responses,
            None
        )
        .is_err()
    );
    let recovered = read();
    assert_eq!(recovered.base_url, old.base_url);
    assert_eq!(recovered.model, old.model);
    assert_eq!(recovered.api_kind, old.api_kind);
    assert_eq!(recovered.api_key_environment, old.api_key_environment);
    assert_eq!(
        provider.destination(),
        "http://127.0.0.1:8080/v1/chat/completions"
    );
    let restored = NativeProvider::new(
        &recovered.base_url,
        &recovered.model,
        recovered.api_kind,
        None,
    )
    .unwrap();
    assert_eq!(restored.destination(), provider.destination());
}

#[test]
fn guided_local_candidate_excludes_remote_destinations_and_secrets() {
    use forge_studio_frontend::assistant_profiles_native::local_candidate;
    let candidate = local_candidate(
        "Local".into(),
        "http://127.0.0.1:1234/v1".into(),
        "model".into(),
    )
    .unwrap();
    assert!(candidate.configuration.api_key_environment.is_none());
    assert!(
        local_candidate(
            "Local".into(),
            "https://example.com/v1".into(),
            "model".into()
        )
        .is_err()
    );
    assert!(
        local_candidate(
            "Local".into(),
            "http://192.168.1.1/v1".into(),
            "model".into()
        )
        .is_err()
    );
    assert!(
        local_candidate(
            "Local".into(),
            "http://127.0.0.1:1234/v1?x=1".into(),
            "model".into()
        )
        .is_err()
    );
}

#[test]
fn first_start_lists_no_profiles_without_creating_inventory() {
    use forge_studio_frontend::assistant_profiles_native;
    let root = std::env::temp_dir().join(format!(
        "forge-ia15-first-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let inventory = root.join("missing.json");
    let directory = root.join("profiles");
    let (profiles, active, _) =
        assistant_profiles_native::candidates(&inventory, &directory, None).unwrap();
    assert!(profiles.is_empty());
    assert!(active.is_none());
    assert!(!inventory.exists());
    assert!(!directory.exists());
    std::fs::remove_dir(root).unwrap();
}

fn sample_configurations() -> (
    forge_studio_frontend::launch_configuration::AssistantConfiguration,
    forge_studio_frontend::launch_configuration::AssistantConfiguration,
) {
    use forge_studio_frontend::launch_configuration::AssistantConfiguration;
    let legacy: AssistantConfiguration = serde_json::from_str(
        r#"{
        "base_url":"http://127.0.0.1:8080/v1", "model":"old-model",
        "api_kind":"chat_completions", "enable_reasoning":false,
        "api_key_environment":"OLD_TEST_KEY", "limits":{"maximum_attempts":1,
        "maximum_input_tokens":1024,"maximum_output_tokens":512,"maximum_micro_usd":0,
        "prices":{"input_per_million":0,"output_per_million":0}}
    }"#,
    )
    .unwrap();
    let candidate: AssistantConfiguration = serde_json::from_str(
        r#"{
        "base_url":"http://127.0.0.1:8081/v1", "model":"new-model",
        "api_kind":"responses", "enable_reasoning":false,
        "api_key_environment":null, "limits":{"maximum_attempts":1,
        "maximum_input_tokens":1024,"maximum_output_tokens":512,"maximum_micro_usd":0,
        "prices":{"input_per_million":0,"output_per_million":0}}
    }"#,
    )
    .unwrap();
    (legacy, candidate)
}
