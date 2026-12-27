use forge_core::{CommandId, EntityId, ModuleId, Vec3};
use forge_gameplay::{
    ActionObservation, GameAction, GameRequest, GameSession, GameplayDocument, ObjectPhysics,
    QuestStatus,
};
use forge_project::{
    assistant::{
        self,
        content::ContentAddition,
        planning::{PlanProposal, PlannedOperation},
        provider::{ApiKind, ProviderRequest, proposal_schema},
        selection::{Region, Selection, SelectionScope},
    },
    audit::AuditStamp,
    authoring::new_terrain,
    zone_authoring::session::{ZoneAction, ZoneEditSession, ZoneRequest},
};
use serde_json::json;

fn id(key: &str) -> EntityId {
    EntityId::deterministic(format!("assistant-content/{key}"))
}
fn region() -> Region {
    Region {
        minimum: Vec3::new(-10.0, -10.0, -10.0),
        maximum: Vec3::new(10.0, 10.0, 10.0),
    }
}
fn session() -> ZoneEditSession {
    let mut session = ZoneEditSession::from_initial_terrain(
        new_terrain("content", "zone", "Existing map").unwrap(),
    )
    .unwrap();
    let document: GameplayDocument = serde_json::from_value(json!({
        "schema":"forge.gameplay","version":1,"module_id":ModuleId::deterministic("content/module"),"area_id":session.head().base.terrain.area_id,"player":id("player"),
        "profile":{"id":"existing-rules","version":1,"interaction_range_m":3.0,"attack_range_m":2.0,"attack_damage":20,"attack_stamina_cost":5,"max_stamina":100,"max_action_receipts":512,"max_events_per_tick":128},
        "actors":[{"id":id("player"),"name":"PRIVATE_PLAYER_NAME","role":"player","position":{"x":0,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":20,"dialogue":null,"patrol":[],"flees_danger":false}],
        "items":[],"objects":[{"id":id("human-door"),"name":"Human door untouched","position":{"x":30,"y":0,"z":0},"kind":{"kind":"door","initially_open":true},"physics":ObjectPhysics::default()}],
        "places":[],"dialogues":[{"id":id("human-dialogue"),"start":id("human-node"),"nodes":[{"id":id("human-node"),"text":"PRIVATE_HUMAN_LINE","choices":[]}]}],"quests":[]
    })).unwrap();
    let document = document
        .with_creator_configuration(document.creator_configuration())
        .unwrap();
    let request = session
        .head()
        .prepare_gameplay(Some(document), CommandId::deterministic("content/setup"))
        .unwrap();
    session.execute(&request).unwrap();
    session
}
fn scope(session: &ZoneEditSession, create_content: bool) -> SelectionScope {
    SelectionScope::new(
        session.head(),
        &Selection {
            create_content,
            zone_properties: !create_content,
            ..Selection::default()
        },
        region(),
    )
    .unwrap()
}
fn addition() -> ContentAddition {
    let actor = |key: &str, x: f32, dialogue: &str| json!({"id":id(key),"name":key,"role":"friendly","position":{"x":x,"y":0,"z":0},"max_vitality":100,"protection":0,"inventory_capacity":10,"dialogue":id(dialogue),"patrol":[],"flees_danger":false});
    let active = json!({"kind":"quest","quest":id("quest"),"status":"active"});
    let resolve = |key: &str| json!({"id":id(&format!("choice-{key}")),"text":key,"condition":active,"effects":[{"kind":"complete_quest_solution","quest":id("quest"),"solution":id(key)},{"kind":"set_door","object":id("door"),"open":true}],"next":null});
    serde_json::from_value(json!({
        "actors":[actor("giver",1.0,"dialogue"),actor("witness",2.0,"testimony")],
        "items":[{"id":id("proof"),"name":"Forest proof","max_stack":5},{"id":id("reward"),"name":"Reward","max_stack":5}],
        "objects":[{"id":id("door"),"name":"Interior door","position":{"x":4,"y":0,"z":0},"kind":{"kind":"door","initially_open":false},"physics":ObjectPhysics::default()},
            {"id":id("pickup"),"name":"Proof in forest","position":{"x":2,"y":0,"z":0},"kind":{"kind":"pickup","item":id("proof"),"quantity":1},"physics":ObjectPhysics::default()}],
        "places":[{"id":id("village"),"name":"Village","position":{"x":0,"y":0,"z":0},"links":[id("forest")]},{"id":id("forest"),"name":"Forest","position":{"x":2,"y":0,"z":0},"links":[id("village"),id("interior")]},{"id":id("interior"),"name":"Interior","position":{"x":4,"y":0,"z":0},"links":[id("forest")]}],
        "dialogues":[{"id":id("dialogue"),"start":id("node"),"nodes":[{"id":id("node"),"text":"Bring evidence or obtain testimony.","choices":[
            {"id":id("accept"),"text":"Accept","condition":{"kind":"quest","quest":id("quest"),"status":"available"},"effects":[{"kind":"accept_quest","quest":id("quest")}],"next":null},resolve("bring-proof"),resolve("reason")]}]},
            {"id":id("testimony"),"start":id("witness-node"),"nodes":[{"id":id("witness-node"),"text":"I witnessed the incident.","choices":[{"id":id("learn"),"text":"Listen","condition":{"kind":"always"},"effects":[{"kind":"set_variable","variable":id("knows"),"value":{"type":"boolean","value":true}}],"next":null}]}]}],
        "quests":[{"id":id("quest"),"name":"Open the refuge","giver":id("giver"),"required_item":id("proof"),"required_quantity":1,"reward_item":id("reward"),"reward_quantity":1}],
        "narrative":{"version":1,"variables":[{"id":id("knows"),"name":"Testimony obtained","initial":{"type":"boolean","value":false}}],"quests":[{"quest":id("quest"),"prerequisites":[],"solutions":[
            {"id":id("bring-proof"),"name":"Collect evidence","condition":{"kind":"has_item","item":id("proof"),"quantity":1},"consume":[{"item":id("proof"),"quantity":1}]},
            {"id":id("reason"),"name":"Use testimony","condition":{"kind":"variable","variable":id("knows"),"comparison":"equal","value":{"type":"boolean","value":true}},"consume":[]}],"failure_condition":null,"journal_available":"Ask the villager.","journal_active":"Collect proof or testimony.","journal_completed":"Refuge opened.","journal_failed":"Refuge remains closed."}]}
    })).unwrap()
}
fn plan(scope: &SelectionScope, content: ContentAddition) -> PlanProposal {
    PlanProposal {
        context_hash: scope.context().content_hash().unwrap(),
        summary: "Synthetic content proposal".into(),
        missing_capabilities: vec![],
        operations: vec![PlannedOperation::AddContent {
            content: Box::new(content),
        }],
    }
}
fn apply_content(session: &mut ZoneEditSession) {
    apply_addition(session, addition());
}

fn apply_addition(session: &mut ZoneEditSession, content: ContentAddition) {
    let scope = scope(session, true);
    let request = plan(&scope, content)
        .compile(
            session.head(),
            &scope,
            CommandId::deterministic("content/add"),
        )
        .unwrap();
    let review = assistant::prepare(
        session,
        &request,
        scope.policy(),
        AuditStamp::ai("synthetic-content-test", "2026-10-22T19:00:00Z").unwrap(),
    )
    .unwrap();
    assert!(
        review
            .changes()
            .iter()
            .all(|change| change.path.starts_with("/corrections/gameplay/"))
    );
    let approval = review.approve(review.content_hash().unwrap()).unwrap();
    assistant::apply(session, scope.policy(), &review, &approval).unwrap();
}

#[test]
fn keyed_places_compile_stable_linked_ids_and_preserve_existing_content() {
    let session = session();
    let denied = scope(&session, false);
    let scope = scope(&session, true);
    let command = CommandId::deterministic("keyed-places");
    let make_plan = |places| PlanProposal {
        context_hash: scope.context().content_hash().unwrap(),
        summary: "Linked places".into(),
        missing_capabilities: vec![],
        operations: vec![PlannedOperation::CreatePlaces { places }],
    };
    let places = serde_json::from_value(json!([
        {"key":"first","name":"First place","position":{"x":0,"y":0,"z":0},"links":["second"]},
        {"key":"second","name":"Second place","position":{"x":2,"y":0,"z":0},"links":["first"]}
    ]))
    .unwrap();
    let plan = make_plan(places);
    let request = plan.compile(session.head(), &scope, command).unwrap();
    assert_eq!(
        request,
        plan.compile(session.head(), &scope, command).unwrap()
    );
    let ZoneAction::Edit(corrections) = request.action else {
        panic!("expected edit")
    };
    let current = corrections.gameplay.as_deref().unwrap();
    let existing = session.head().corrections.gameplay.as_deref().unwrap();
    assert_eq!(current.actors, existing.actors);
    assert_eq!(current.objects, existing.objects);
    assert_eq!(current.dialogues, existing.dialogues);
    assert_eq!(current.profile, existing.profile);
    assert_eq!(current.creator, existing.creator);
    assert_eq!(current.places.len(), 2);
    assert_eq!(current.places[0].links, vec![current.places[1].id]);
    assert_eq!(current.places[1].links, vec![current.places[0].id]);
    assert_ne!(current.places[0].id, current.places[1].id);
    let schema = proposal_schema(scope.context()).unwrap();
    assert!(schema.to_string().contains("create_places"));
    let PlannedOperation::CreatePlaces { places } = &plan.operations[0] else {
        unreachable!()
    };
    for invalid in [
        vec![],
        vec![places[0].clone(); 33],
        vec![places[0].clone(), places[0].clone()],
        vec![places[0].clone()], // unresolved link to another proposal
    ] {
        assert!(
            make_plan(invalid)
                .compile(session.head(), &scope, command)
                .is_err()
        );
    }
    for mutate in 0..4 {
        let mut invalid = places.clone();
        match mutate {
            0 => invalid[0].key = "../path".into(),
            1 => invalid[0].links.push("second".into()),
            2 => invalid[0].position.x = 11.0,
            _ => invalid[0].links = vec![id("human-door").to_string()],
        }
        assert!(
            make_plan(invalid)
                .compile(session.head(), &scope, command)
                .is_err()
        );
    }
    assert!(
        !proposal_schema(denied.context())
            .unwrap()
            .to_string()
            .contains("create_places")
    );
}

#[test]
fn additive_adventure_is_one_reviewed_transaction_and_preserves_existing_content_after_reopen_and_undo()
 {
    let mut session = session();
    let before = session.head().corrections.clone();
    let original = before.gameplay.as_ref().unwrap();
    apply_content(&mut session);
    let restored = ZoneEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    let document = restored.head().corrections.gameplay.as_ref().unwrap();
    assert_eq!(document.player, original.player);
    assert_eq!(document.profile, original.profile);
    assert_eq!(document.creator, original.creator);
    assert_eq!(
        document.actor(original.player),
        original.actor(original.player)
    );
    assert_eq!(
        document.object(id("human-door")),
        original.object(id("human-door"))
    );
    assert_eq!(
        document.dialogue(id("human-dialogue")),
        original.dialogue(id("human-dialogue"))
    );
    assert_eq!(document.places.len(), 3);
    assert_eq!(
        document.narrative.as_ref().unwrap().quests[0]
            .solutions
            .len(),
        2
    );
    let request = ZoneRequest {
        command_id: CommandId::deterministic("content/undo"),
        expected_revision: session.head().revision,
        expected_hash: session.head().content_hash().unwrap(),
        action: ZoneAction::Undo,
    };
    session.execute(&request).unwrap();
    assert_eq!(session.head().corrections, before);
}

fn act(game: &mut GameSession, key: &str, action: GameAction) {
    game.execute(
        &GameRequest {
            command_id: CommandId::deterministic(format!("content/play/{key}")),
            expected_sequence: game.state().sequence,
            actor: id("player"),
            action,
        },
        ActionObservation {
            line_of_sight: true,
            ..Default::default()
        },
    )
    .unwrap();
}
#[test]
fn both_authored_solutions_are_playable_and_the_consequence_survives_a_save_without_a_provider() {
    let mut session = session();
    apply_content(&mut session);
    play_solutions(&session, &["bring-proof", "reason"]);
}

fn play_solutions(session: &ZoneEditSession, solutions: &[&str]) {
    let document = session
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let hash = session.head().content_hash().unwrap();
    for &solution in solutions {
        let mut game = GameSession::new(document.clone(), hash).unwrap();
        act(
            &mut game,
            "accept",
            GameAction::ChooseDialogue {
                speaker: id("giver"),
                node: id("node"),
                choice: id("accept"),
            },
        );
        if solution != "reason" {
            act(
                &mut game,
                "pickup",
                GameAction::Pickup {
                    object: id("pickup"),
                },
            );
        }
        if solution != "bring-proof" {
            act(
                &mut game,
                "learn",
                GameAction::ChooseDialogue {
                    speaker: id("witness"),
                    node: id("witness-node"),
                    choice: id("learn"),
                },
            );
        }
        act(
            &mut game,
            "resolve",
            GameAction::ChooseDialogue {
                speaker: id("giver"),
                node: id("node"),
                choice: id(&format!("choice-{solution}")),
            },
        );
        let saved = game.save_bytes().unwrap();
        let resumed = GameSession::resume(document.clone(), hash, &saved, false).unwrap();
        assert_eq!(resumed.state().quests[&id("quest")], QuestStatus::Completed);
        assert!(resumed.state().objects[&id("door")].open);
        assert_eq!(resumed.quest_journal()[0].solution, Some(id(solution)));
        assert_eq!(
            resumed.state().actors[&id("player")].inventory[&id("reward")],
            1
        );
        assert_eq!(resumed.state(), game.state());
    }
}

#[test]
fn repeated_quest_completion_is_rejected_only_within_the_same_choice() {
    let session = session();
    let before = session.archive_bytes().unwrap();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("content/repeated-completion");
    let content = addition();
    for other in [1, 2] {
        let mut duplicate = content.clone();
        let choices = &mut duplicate.dialogues[0].nodes[0].choices;
        let effect = choices[other].effects[0].clone();
        let label = choices[1].text.clone();
        choices[1].effects.push(effect);
        let error = plan(&scope, duplicate)
            .compile(session.head(), &scope, command)
            .unwrap_err();
        assert!(
            error.contains(&label) && error.contains("deux fois la même quête"),
            "{error}"
        );
        assert_eq!(session.archive_bytes().unwrap(), before);
    }
    plan(&scope, content)
        .compile(session.head(), &scope, command)
        .unwrap();
}

#[test]
fn conditional_quest_variant_rejects_blocked_paths_and_preserves_three_playable_solutions() {
    use forge_gameplay::{Condition, DialogueEffect};

    let mut session = session();
    let before = session.archive_bytes().unwrap();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("content/conditional-variant");
    let mut content = addition();
    let flow = &mut content.narrative.as_mut().unwrap().quests[0];
    let mut combined = flow.solutions[0].clone();
    combined.id = id("combined");
    combined.name = "Proof and testimony".into();
    combined.condition = Condition::All {
        conditions: flow.solutions.iter().map(|s| s.condition.clone()).collect(),
    };
    flow.solutions.push(combined);
    let choices = &mut content.dialogues[0].nodes[0].choices;
    let mut branch = choices[1].clone();
    branch.id = id("choice-combined");
    branch.text = "Both accounts".into();
    branch.effects[0] = DialogueEffect::CompleteQuestSolution {
        quest: id("quest"),
        solution: id("combined"),
    };
    let completed = Condition::Quest {
        quest: id("quest"),
        status: QuestStatus::Completed,
    };
    branch.condition = Condition::Any {
        conditions: vec![completed.clone(), branch.condition],
    };
    choices.push(branch);

    let mut blocked = content.clone();
    blocked.dialogues[0].nodes[0].choices[3].condition = Condition::All {
        conditions: vec![Condition::Always, completed.clone()],
    };
    let error = plan(&scope, blocked)
        .compile(session.head(), &scope, command)
        .unwrap_err();
    assert!(error.contains("Both accounts"));
    let mut blocked = content.clone();
    blocked.narrative.as_mut().unwrap().quests[0].solutions[2].condition = Condition::Any {
        conditions: vec![
            completed,
            Condition::Quest {
                quest: id("quest"),
                status: QuestStatus::Failed,
            },
        ],
    };
    let error = plan(&scope, blocked)
        .compile(session.head(), &scope, command)
        .unwrap_err();
    assert!(error.contains("Proof and testimony"));
    assert_eq!(session.archive_bytes().unwrap(), before);

    let mut immediate = content.clone();
    let choice = &mut immediate.dialogues[0].nodes[0].choices[3];
    choice.condition = Condition::Quest {
        quest: id("quest"),
        status: QuestStatus::Available,
    };
    choice
        .effects
        .insert(0, DialogueEffect::AcceptQuest { quest: id("quest") });
    plan(&scope, immediate)
        .compile(session.head(), &scope, command)
        .unwrap();
    apply_addition(&mut session, content);
    let reopened = ZoneEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    play_solutions(&reopened, &["bring-proof", "reason", "combined"]);
}

#[test]
fn creation_requires_its_own_scope_and_discloses_rules_without_unselected_content() {
    let session = session();
    let denied = scope(&session, false);
    assert!(
        plan(&denied, addition())
            .compile(session.head(), &denied, CommandId::deterministic("denied"))
            .is_err()
    );
    let allowed = scope(&session, true);
    let context = serde_json::to_string(allowed.context()).unwrap();
    assert!(!context.contains("PRIVATE_PLAYER_NAME"));
    assert!(!context.contains("PRIVATE_HUMAN_LINE"));
    assert!(!context.contains("Human door untouched"));
    assert!(context.contains("existing-rules"));
    let request = |scope: &SelectionScope| {
        ProviderRequest::new(
            ApiKind::ChatCompletions,
            "http://127.0.0.1:8080/v1/chat/completions",
            "fixture-model",
            "Create content",
            scope.context(),
            4096,
        )
        .unwrap()
    };
    assert!(
        request(&allowed)
            .approve_outbound(request(&denied).content_hash().unwrap())
            .is_err()
    );
    assert!(
        proposal_schema(allowed.context())
            .unwrap()
            .get("$defs")
            .is_some()
    );
    assert!(
        proposal_schema(denied.context())
            .unwrap()
            .get("$defs")
            .is_none()
    );
}

#[test]
fn collisions_hidden_references_outside_positions_and_player_replacement_fail_before_mutation() {
    let session = session();
    let scope = scope(&session, true);
    let mut cases = Vec::new();
    let mut value = addition();
    value.actors[0].id = id("player");
    cases.push(value);
    let mut value = addition();
    value.actors[0].role = forge_gameplay::ActorRole::Player;
    cases.push(value);
    let mut value = addition();
    value.actors[0].position.x = 11.0;
    cases.push(value);
    let mut value = addition();
    value.actors[0].patrol = vec![Vec3::new(11.0, 0.0, 0.0)];
    cases.push(value);
    let mut value = addition();
    value.objects[0].physics.supports.push(id("human-door"));
    cases.push(value);
    let mut value = addition();
    value.objects[0].id = id("human-door");
    cases.push(value);
    let mut value = addition();
    value.dialogues[0].nodes[0].choices[1]
        .effects
        .push(forge_gameplay::DialogueEffect::SetDoor {
            object: id("human-door"),
            open: false,
        });
    cases.push(value);
    let mut value = addition();
    value.quests[0].giver = id("player");
    cases.push(value);
    let mut value = addition();
    value.places[0].position.z = 11.0;
    cases.push(value);
    let before = session.archive_bytes().unwrap();
    for content in cases {
        assert!(
            plan(&scope, content)
                .compile(
                    session.head(),
                    &scope,
                    CommandId::deterministic("content/refused")
                )
                .is_err()
        );
        assert_eq!(session.archive_bytes().unwrap(), before);
    }
}

#[test]
fn content_cannot_enable_hidden_surfaces_or_add_scripts_profiles_and_module_settings() {
    let mut session = session();
    let mut document = session
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    document
        .creator
        .as_mut()
        .unwrap()
        .surfaces
        .retain(|surface| *surface != forge_gameplay::CreatorSurface::Quests);
    let request = session
        .head()
        .prepare_gameplay(
            Some(document),
            CommandId::deterministic("content/hide-quests"),
        )
        .unwrap();
    session.execute(&request).unwrap();
    let scope = scope(&session, true);
    assert!(
        plan(&scope, addition())
            .compile(
                session.head(),
                &scope,
                CommandId::deterministic("content/hidden")
            )
            .is_err()
    );
    for field in [
        "profile",
        "player",
        "module_id",
        "scripting",
        "creator",
        "root",
    ] {
        let mut value = serde_json::to_value(addition()).unwrap();
        value[field] = json!("forbidden");
        assert!(serde_json::from_value::<ContentAddition>(value).is_err());
    }
}

fn quest_draft() -> forge_project::assistant::content::quest::FetchQuestDraft {
    serde_json::from_value(json!({"key":"refuge","name":"Ouvrir le refuge",
        "giver":{"name":"Gardien","position":{"x":1,"y":0,"z":0},"greeting":"Apportez une preuve ou un temoignage."},
        "accept_text":"Je vais enqueter.","collection":{"name":"Recueillir une preuve","choice_text":"Voici la preuve.","item_name":"Preuve","pickup_name":"Preuve dans la foret","position":{"x":2,"y":0,"z":0},"quantity":1},
        "alternatives":[{"approach":"testimony","key":"witness","name":"Ecouter le temoin","choice_text":"Le temoin confirme.","witness":{"name":"Temoin","position":{"x":2,"y":0,"z":0},"greeting":"Je confirme les faits."},"learn_text":"Ecouter"}],
        "reward_name":"Insigne","reward_quantity":1,
        "journal":{"available":"Parler au gardien.","active":"Chercher preuve ou temoignage.","completed":"Refuge ouvert.","failed":"Refuge ferme."},
        "door":{"name":"Porte du refuge","position":{"x":4,"y":0,"z":0},"initially_open":false,"open_after_completion":true}
    })).unwrap()
}

#[test]
fn concise_quest_command_expands_into_editable_content_with_deterministic_identities_and_two_playable_solutions()
 {
    let mut session = session();
    let existing = session.head().corrections.gameplay.clone().unwrap();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("concise-quest");
    let draft = quest_draft();
    let content = draft.expand(command).unwrap();
    assert_eq!(content, draft.expand(command).unwrap());
    assert_ne!(
        content,
        draft
            .expand(CommandId::deterministic("other-quest"))
            .unwrap()
    );
    let compact = serde_json::to_vec(&draft).unwrap().len();
    let expanded = serde_json::to_vec(&content).unwrap().len();
    assert!(compact < expanded);
    let plan = PlanProposal {
        context_hash: scope.context().content_hash().unwrap(),
        summary: "Concise authored quest".into(),
        missing_capabilities: vec![],
        operations: vec![PlannedOperation::CreateFetchQuest {
            quest: Box::new(draft),
        }],
    };
    let request = plan.compile(session.head(), &scope, command).unwrap();
    let review = assistant::prepare(
        &session,
        &request,
        scope.policy(),
        AuditStamp::ai("synthetic-quest-test", "2026-10-22T20:00:00Z").unwrap(),
    )
    .unwrap();
    let approval = review.approve(review.content_hash().unwrap()).unwrap();
    assistant::apply(&mut session, scope.policy(), &review, &approval).unwrap();
    let restored = ZoneEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    let document = restored.head().corrections.gameplay.as_deref().unwrap();
    assert_eq!(document.actor(id("player")), existing.actor(id("player")));
    assert_eq!(document.profile, existing.profile);
    assert_eq!(document.creator, existing.creator);
    play_saved_solutions(document, restored.head().content_hash().unwrap());
    println!(
        "{}",
        json!({"concise_bytes":compact,"expanded_bytes":expanded})
    );
}

#[test]
fn new_quest_links_are_atomic_and_undo_redo_restore_the_group() {
    use forge_gameplay::DialogueEffect;

    let mut session = session();
    let before = session.head().corrections.clone();
    let archive_before = session.archive_bytes().unwrap();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("linked-quest");
    let content = quest_draft().expand(command).unwrap();
    let flow = &content.narrative.as_ref().unwrap().quests[0];
    let quest = flow.quest;
    let door = content
        .objects
        .iter()
        .find(|object| matches!(object.kind, forge_gameplay::ObjectKind::Door { .. }))
        .unwrap()
        .id;
    assert_eq!(flow.solutions.len(), 2);
    for (choice, solution) in content.dialogues[0].nodes[0]
        .choices
        .iter()
        .skip(1)
        .zip(&flow.solutions)
    {
        assert!(choice.effects.iter().any(|effect| matches!(effect, DialogueEffect::CompleteQuestSolution { quest: q, solution: s } if *q == quest && *s == solution.id)));
        assert!(choice.effects.iter().any(|effect| matches!(effect, DialogueEffect::SetDoor { object, open: true } if *object == door)));
    }

    let mut broken = content.clone();
    let last = broken
        .dialogues
        .iter_mut()
        .flat_map(|dialogue| &mut dialogue.nodes)
        .flat_map(|node| &mut node.choices)
        .filter(|choice| {
            choice
                .effects
                .iter()
                .any(|effect| matches!(effect, DialogueEffect::SetDoor { .. }))
        })
        .last()
        .unwrap();
    for effect in &mut last.effects {
        if let DialogueEffect::SetDoor { object, .. } = effect {
            *object = id("missing-door");
        }
    }
    let rejected = plan(&scope, broken)
        .compile(session.head(), &scope, command)
        .and_then(|request| {
            assistant::prepare(
                &session,
                &request,
                scope.policy(),
                AuditStamp::ai("linked-quest-test", "2026-10-22T20:00:00Z").unwrap(),
            )
        });
    assert!(rejected.is_err());
    assert_eq!(session.head().corrections, before);
    assert_eq!(session.archive_bytes().unwrap(), archive_before);

    let plan = plan(&scope, content);
    let request = plan.compile(session.head(), &scope, command).unwrap();
    let review = assistant::prepare(
        &session,
        &request,
        scope.policy(),
        AuditStamp::ai("linked-quest-test", "2026-10-22T20:00:00Z").unwrap(),
    )
    .unwrap();
    assert_eq!(review.receipt().inverse, before);
    let approval = review.approve(review.content_hash().unwrap()).unwrap();
    assistant::apply(&mut session, scope.policy(), &review, &approval).unwrap();
    let applied = session.head().corrections.clone();
    let document = applied.gameplay.as_ref().unwrap();
    assert_eq!(
        document.object(id("human-door")),
        before.gameplay.as_ref().unwrap().object(id("human-door"))
    );
    assert!(document.object(door).is_some());
    assert!(document.quests.iter().any(|q| q.id == quest));
    for (key, action) in [("undo", ZoneAction::Undo), ("redo", ZoneAction::Redo)] {
        let request = ZoneRequest {
            command_id: CommandId::deterministic(format!("linked-quest/{key}")),
            expected_revision: session.head().revision,
            expected_hash: session.head().content_hash().unwrap(),
            action,
        };
        session.execute(&request).unwrap();
        if key == "undo" {
            assert_eq!(session.head().corrections, before);
        } else {
            assert_eq!(session.head().corrections, applied);
        }
    }
    let reopened = ZoneEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    assert_eq!(reopened.head().corrections, applied);
}

#[test]
fn concise_quest_still_refuses_ungranted_regions_duplicate_keys_and_invalid_quantities() {
    let session = session();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("refused-quest");
    let mut outside = quest_draft();
    outside.giver.position.x = 11.0;
    assert!(
        outside
            .expand(command)
            .unwrap()
            .compile(session.head(), &scope, command)
            .is_err()
    );
    let mut duplicate = quest_draft();
    duplicate
        .alternatives
        .push(duplicate.alternatives[0].clone());
    assert!(duplicate.expand(command).is_err());
    let mut excessive = quest_draft();
    excessive.reward_quantity = 10_001;
    assert!(excessive.expand(command).is_err());
    let mut invalid = quest_draft();
    invalid.key = "../untrusted".into();
    assert!(invalid.expand(command).is_err());
    let denied = SelectionScope::new(
        session.head(),
        &Selection {
            zone_properties: true,
            ..Selection::default()
        },
        region(),
    )
    .unwrap();
    assert!(
        quest_draft()
            .expand(command)
            .unwrap()
            .compile(session.head(), &denied, command)
            .is_err()
    );
}

#[test]
fn concise_combat_alternative_uses_existing_damage_rules_and_persists_its_solution() {
    use forge_project::assistant::content::quest::QuestAlternative;
    let mut session = session();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("combat-quest");
    let mut draft = quest_draft();
    draft.alternatives = vec![QuestAlternative::Defeat {
        key: "threat".into(),
        name: "Ecarter la menace".into(),
        choice_text: "La menace est ecartee.".into(),
        enemy_name: "Adversaire".into(),
        position: Vec3::new(1.5, 0.0, 0.0),
        vitality: 20,
        protection: 0,
    }];
    let request = draft
        .expand(command)
        .unwrap()
        .compile(session.head(), &scope, command)
        .unwrap();
    session.execute(&request).unwrap();
    play_saved_solutions(
        session.head().corrections.gameplay.as_deref().unwrap(),
        session.head().content_hash().unwrap(),
    );
}

fn real_action(
    game: &mut GameSession,
    document: &GameplayDocument,
    action: GameAction,
) -> forge_gameplay::GameReceipt {
    game.execute(
        &GameRequest {
            command_id: CommandId::deterministic(format!(
                "saved-real-content/{}",
                game.state().sequence
            )),
            expected_sequence: game.state().sequence,
            actor: document.player,
            action,
        },
        ActionObservation {
            line_of_sight: true,
            ..Default::default()
        },
    )
    .unwrap()
}

fn real_choice(
    document: &GameplayDocument,
    speaker: EntityId,
    predicate: impl Fn(&forge_gameplay::DialogueEffect) -> bool,
) -> GameAction {
    let dialogue = document
        .dialogue(document.actor(speaker).unwrap().dialogue.unwrap())
        .unwrap();
    let node = dialogue
        .nodes
        .iter()
        .find(|node| node.id == dialogue.start)
        .unwrap();
    let choice = node
        .choices
        .iter()
        .find(|choice| choice.effects.iter().any(&predicate))
        .unwrap();
    GameAction::ChooseDialogue {
        speaker,
        node: node.id,
        choice: choice.id,
    }
}

fn has_item_condition(condition: &forge_gameplay::Condition) -> bool {
    match condition {
        forge_gameplay::Condition::HasItem { .. } => true,
        forge_gameplay::Condition::All { conditions }
        | forge_gameplay::Condition::Any { conditions } => {
            conditions.iter().any(has_item_condition)
        }
        _ => false,
    }
}

/// Observations are synthetic; native rendering, navigation and UI remain separate.
#[test]
#[ignore = "Reads the saved real-provider archive from an explicitly supplied qualification root"]
fn saved_real_provider_story_plays_each_solution_and_retains_consequence() {
    let root = std::path::PathBuf::from(
        std::env::var("OPENRPG_GATE6_TEST_ROOT").expect("saved provider evidence root"),
    );
    let session = ZoneEditSession::from_archive_bytes(
        &std::fs::read(root.join("source.archive.json")).unwrap(),
    )
    .unwrap();
    let document = session.head().corrections.gameplay.as_deref().unwrap();
    let hash = session.head().content_hash().unwrap();
    let branches = play_saved_solutions(document, hash);
    println!(
        "{}",
        json!({"evidence_root":root,"source_hash":hash,"branches":branches,"provider_called":false,"observations":"synthetic line of sight; not native game or UI qualification"})
    );
}

fn play_saved_solutions(
    document: &GameplayDocument,
    hash: forge_core::ContentHash,
) -> Vec<serde_json::Value> {
    use forge_gameplay::{DialogueEffect, ObjectKind};
    assert_eq!(document.quests.len(), 1);
    let quest = &document.quests[0];
    let flow = &document.narrative.as_ref().unwrap().quests[0];
    assert_eq!(flow.solutions.len(), 2);
    let mut branches = Vec::new();
    for solution in &flow.solutions {
        let mut game = GameSession::new(document.clone(), hash).unwrap();
        let accept = real_choice(
            document,
            quest.giver,
            |effect| matches!(effect, DialogueEffect::AcceptQuest{quest:id} if *id==quest.id),
        );
        real_action(&mut game, document, accept);
        if has_item_condition(&solution.condition) {
            let pickup = document.objects.iter().find(|object|matches!(&object.kind,ObjectKind::Pickup{item,..} if *item==quest.required_item)).unwrap();
            real_action(
                &mut game,
                document,
                GameAction::Pickup { object: pickup.id },
            );
        } else if let forge_gameplay::Condition::ActorDefeated { actor: target } =
            solution.condition
        {
            game.execute(
                &GameRequest {
                    command_id: CommandId::deterministic("saved-real-content/confirmed-hit"),
                    expected_sequence: game.state().sequence,
                    actor: document.player,
                    action: GameAction::Attack { target },
                },
                ActionObservation {
                    line_of_sight: true,
                    confirmed_contact: true,
                    ..Default::default()
                },
            )
            .unwrap();
        } else {
            let witness = document
                .actors
                .iter()
                .find(|actor| actor.id != quest.giver && actor.dialogue.is_some())
                .unwrap();
            let testimony = real_choice(document, witness.id, |effect| {
                matches!(effect, DialogueEffect::SetVariable { .. })
            });
            real_action(&mut game, document, testimony);
        }
        assert!(game.condition(document.player, &solution.condition));
        let complete = real_choice(
            document,
            quest.giver,
            |effect| matches!(effect,DialogueEffect::CompleteQuestSolution{quest:id,solution:selected} if *id==quest.id && *selected==solution.id),
        );
        let receipt = real_action(&mut game, document, complete);
        let saved = game.save_bytes().unwrap();
        let mut resumed = GameSession::resume(document.clone(), hash, &saved, false).unwrap();
        assert_eq!(resumed.state(), game.state());
        assert_eq!(resumed.state().quests[&quest.id], QuestStatus::Completed);
        assert_eq!(resumed.quest_journal()[0].solution, Some(solution.id));
        assert_eq!(
            resumed.state().actors[&document.player].inventory[&quest.reward_item.unwrap()],
            quest.reward_quantity
        );
        let doors: Vec<_> = document
            .objects
            .iter()
            .filter(|object| matches!(object.kind, ObjectKind::Door { .. }))
            .collect();
        assert!(!doors.is_empty());
        assert!(
            doors
                .iter()
                .all(|door| resumed.state().objects[&door.id].open)
        );
        assert_eq!(
            resumed
                .execute(&receipt.request, ActionObservation::default())
                .unwrap(),
            receipt
        );
        assert_eq!(resumed.state(), game.state());
        branches.push(json!({"solution":solution.id,"name":solution.name,"steps":game.state().sequence,"saved_bytes":saved.len(),"consequence":"door open; one reward; replay identical"}));
    }
    branches
}

#[test]
fn model_addition_resolves_nested_keys_and_replays_legacy_ids() {
    let session = session();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("keys");
    let original = plan(&scope, addition());
    let archive = serde_json::to_vec(&original).unwrap();
    let read = PlanProposal::from_bytes(&archive).unwrap();
    assert_eq!(read, original);
    assert_eq!(
        read.compile(session.head(), &scope, command).unwrap(),
        original.compile(session.head(), &scope, command).unwrap()
    );
    let parse =
        |bytes: &[u8]| PlanProposal::from_model(bytes, original.context_hash, Some(id("player")));
    assert!(parse(&archive).is_err());
    let mut text = String::from_utf8(archive).unwrap();
    for key in [
        "giver",
        "witness",
        "proof",
        "reward",
        "door",
        "pickup",
        "village",
        "forest",
        "interior",
        "dialogue",
        "node",
        "accept",
        "choice-bring-proof",
        "choice-reason",
        "testimony",
        "witness-node",
        "learn",
        "quest",
        "knows",
        "bring-proof",
        "reason",
    ] {
        text = text.replace(&id(key).to_string(), key);
    }
    let duplicate = text.replacen(r#""id":"giver""#, r#""id":"bogus","id":"giver""#, 1);
    assert!(parse(duplicate.as_bytes()).is_err());
    let resolved = parse(text.as_bytes()).unwrap();
    let request = resolved.compile(session.head(), &scope, command).unwrap();
    let replay = PlanProposal::from_bytes(&serde_json::to_vec(&resolved).unwrap()).unwrap();
    assert_eq!(
        request,
        replay.compile(session.head(), &scope, command).unwrap()
    );
    let PlannedOperation::AddContent { content } = &resolved.operations[0] else {
        panic!()
    };
    assert_eq!(content.actors[0].name, "giver");
    assert_ne!(content.actors[0].id, id("giver"));
    assert_eq!(content.quests[0].giver, content.actors[0].id);
    let mut wire: serde_json::Value = serde_json::from_str(&text).unwrap();
    wire["operations"][0]["content"]["actors"]
        .as_array_mut()
        .unwrap()
        .reverse();
    let reordered = parse(&serde_json::to_vec(&wire).unwrap()).unwrap();
    let PlannedOperation::AddContent { content: other } = &reordered.operations[0] else {
        panic!()
    };
    assert_eq!(other.actors[1], content.actors[0]);
    assert_eq!(other.quests, content.quests);
    for field in ["definition", "subject", "observer", "scope"] {
        let mut bad = wire.clone();
        bad["operations"][0]["content"]["narrative"]["quests"][0][field] = json!("personal");
        assert!(parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
    for invalid in ["quest", "@player", "bad key", ""] {
        let mut bad = wire.clone();
        bad["operations"][0]["content"]["items"][0]["id"] = json!(invalid);
        assert!(parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
    wire["operations"][0]["content"]["quests"][0]["giver"] = json!("unknown");
    assert!(parse(&serde_json::to_vec(&wire).unwrap()).is_err());
}

#[test]
#[ignore = "Reads a saved Gate 6 job and source archive from the supplied qualification root"]
fn historical_addition_preserves_the_original_transaction_and_rejects_stale_replay() {
    use forge_project::zone_authoring::session::ZoneReceipt;
    let root = std::path::PathBuf::from(std::env::var("OPENRPG_GATE6_TEST_ROOT").unwrap());
    let read = |file: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(root.join(file)).unwrap()).unwrap()
    };
    let archive = read("source.archive.json");
    let job = read("assistant-jobs/b8709d6e-3686-562f-bdcb-25c6ebdd8335/authoring.json");
    let bytes = serde_json::to_vec(&job["events"][1]["result"]["proposal"]).unwrap();
    let saved = PlanProposal::from_bytes(&bytes).unwrap();
    let receipt: ZoneReceipt = serde_json::from_value(archive["receipts"][1].clone()).unwrap();
    let after =
        ZoneEditSession::from_archive_bytes(&serde_json::to_vec(&archive).unwrap()).unwrap();
    let command = receipt.request.command_id;
    assert_eq!(after.head().content_hash().unwrap(), receipt.resulting_hash);
    assert!(
        saved
            .compile(after.head(), &scope(&after, true), command)
            .is_err()
    );
    let mut before = after.head().clone();
    before.revision = receipt.request.expected_revision;
    before.corrections = receipt.inverse;
    assert_eq!(
        before.content_hash().unwrap(),
        receipt.request.expected_hash
    );
    let current = SelectionScope::new(
        &before,
        &Selection {
            create_content: true,
            ..Selection::default()
        },
        region(),
    )
    .unwrap();
    // The historical grant predates create_places. Confirm that this is the
    // only change before comparing a fresh, in-memory preview on the same base.
    let mut prior = current.context().clone();
    prior
        .supported_operations
        .retain(|name| name != "create_places");
    assert_eq!(saved.context_hash, prior.content_hash().unwrap());
    let preview = PlanProposal {
        context_hash: current.context().content_hash().unwrap(),
        ..saved.clone()
    };
    assert_eq!(
        preview.compile(&before, &current, command).unwrap(),
        receipt.request
    );
    assert_eq!(PlanProposal::from_bytes(&bytes).unwrap(), saved);
    assert_eq!(after.head().content_hash().unwrap(), receipt.resulting_hash);
}

#[test]
fn quest_choice_checks_acceptance_and_terminal_effects_in_order() {
    use forge_gameplay::{Condition, DialogueEffect};
    let session = session();
    let before = session.archive_bytes().unwrap();
    let scope = scope(&session, true);
    let command = CommandId::deterministic("content/quest-order");
    let quest = id("quest");
    let accept = DialogueEffect::AcceptQuest { quest };
    let fail = DialogueEffect::FailQuest { quest };
    let mut valid = addition();
    valid.narrative.as_mut().unwrap().quests[0].failure_condition = Some(Condition::Always);
    let finish = valid.dialogues[0].nodes[0].choices[1].effects[0].clone();
    for (status, effects, hint) in [
        (QuestStatus::Active, vec![accept.clone()], "À découvrir"),
        (QuestStatus::Available, vec![fail.clone()], "En cours"),
        (
            QuestStatus::Available,
            vec![accept.clone(), accept.clone()],
            "une seule acceptation",
        ),
        (
            QuestStatus::Active,
            vec![finish.clone(), accept],
            "avant tout effet de fin",
        ),
        (
            QuestStatus::Active,
            vec![fail.clone(), finish],
            "un seul effet de fin",
        ),
    ] {
        let mut bad = valid.clone();
        let choice = &mut bad.dialogues[0].nodes[0].choices[0];
        let label = choice.text.clone();
        choice.condition = Condition::All {
            conditions: vec![Condition::Always, Condition::Quest { quest, status }],
        };
        choice.effects = effects;
        let error = plan(&scope, bad)
            .compile(session.head(), &scope, command)
            .unwrap_err();
        assert!(error.contains(&label) && error.contains(hint), "{error}");
        assert_eq!(session.archive_bytes().unwrap(), before);
    }
    valid.dialogues[0].nodes[0].choices[1].effects = vec![fail];
    plan(&scope, valid)
        .compile(session.head(), &scope, command)
        .unwrap();
    assert_eq!(session.archive_bytes().unwrap(), before);
}

#[test]
fn selected_blocked_quest_status_repairs_only_one_leaf_and_keeps_three_solutions_playable() {
    let (mut session, blocked, target) = blocked_quest_fixture();
    let selection = Selection {
        quest_statuses: vec![target.clone()],
        ..Selection::default()
    };
    let scope = SelectionScope::new(session.head(), &selection, region()).unwrap();
    let candidates = forge_project::assistant::quest_repair::candidates(&blocked, region());
    assert!(candidates.iter().any(|entry| entry.target == target));
    let plan = PlanProposal {
        context_hash: scope.context().content_hash().unwrap(),
        summary: "Unblock one condition".into(),
        missing_capabilities: vec![],
        operations: vec![PlannedOperation::RepairQuestStatus {
            target: target.clone(),
        }],
    };
    let request = plan
        .compile(
            session.head(),
            &scope,
            CommandId::deterministic("quest-repair/fix"),
        )
        .unwrap();
    let review = assistant::prepare(
        &session,
        &request,
        scope.policy(),
        AuditStamp::ai("test", "2026-10-22T20:00:00Z").unwrap(),
    )
    .unwrap();
    assert_eq!(review.changes().len(), 1);
    assert!(review.changes()[0].path.ends_with("/conditions/0/status"));
    let rejected = PlanProposal {
        operations: vec![PlannedOperation::SetDialogueText {
            dialogue_id: id("human-dialogue"),
            node_id: id("human-node"),
            text: "forbidden".into(),
        }],
        ..plan.clone()
    };
    assert!(
        rejected
            .compile(
                session.head(),
                &scope,
                CommandId::deterministic("quest-repair/forbidden")
            )
            .is_err()
    );
    let approval = review.approve(review.content_hash().unwrap()).unwrap();
    assistant::apply(&mut session, scope.policy(), &review, &approval).unwrap();
    let fixed = session.head().corrections.gameplay.as_deref().unwrap();
    assert_eq!(fixed.dialogues, blocked.dialogues);
    assert_eq!(
        &fixed.narrative.as_ref().unwrap().quests[0].solutions[..2],
        &blocked.narrative.as_ref().unwrap().quests[0].solutions[..2]
    );
    let applied = session.head().corrections.clone();
    for (name, action) in [("undo", ZoneAction::Undo), ("redo", ZoneAction::Redo)] {
        let command = ZoneRequest {
            command_id: CommandId::deterministic(format!("quest-repair/{name}")),
            expected_revision: session.head().revision,
            expected_hash: session.head().content_hash().unwrap(),
            action,
        };
        session.execute(&command).unwrap();
    }
    assert_eq!(session.head().corrections, applied);
    let reopened = ZoneEditSession::from_archive_bytes(&session.archive_bytes().unwrap()).unwrap();
    assert_three_playable_solutions(&reopened);
}

#[test]
fn quest_facts_are_selected_revision_bound_and_never_trust_a_forged_summary() {
    use forge_project::assistant::quest_facts;
    let mut session = session();
    let scope = scope(&session, true);
    let request = plan(&scope, addition())
        .compile(
            session.head(),
            &scope,
            CommandId::deterministic("quest-facts/create"),
        )
        .unwrap();
    session.execute(&request).unwrap();
    let base = session.head().content_hash().unwrap();
    let facts = quest_facts::inspect(session.head(), base, &[id("quest")]).unwrap();
    assert_eq!(facts.quests.len(), 1);
    assert_eq!(facts.quests[0].solutions.len(), 2);
    assert!(
        !serde_json::to_string(&facts)
            .unwrap()
            .contains("PRIVATE_HUMAN_LINE")
    );
    assert!(quest_facts::verify(session.head(), &facts, &[id("quest")]).is_ok());
    assert_quest_guide(&mut facts.quests[0].clone());
    let mut forged = facts.clone();
    forged.quests[0].name = "Invented".into();
    assert!(quest_facts::verify(session.head(), &forged, &[id("quest")]).is_err());
    assert!(quest_facts::verify(session.head(), &facts, &[id("missing")]).is_err());
    assert!(quest_facts::inspect(session.head(), base, &[id("quest"), id("quest")]).is_err());
    assert!(quest_facts::inspect(session.head(), base, &[id("missing")]).is_err());
    let rename = session
        .head()
        .prepare_terrain_action(
            forge_project::terrain_edit::TerrainAction::Edit(
                forge_project::terrain_edit::TerrainEdit::Rename {
                    name: "Changed".into(),
                },
            ),
            CommandId::deterministic("quest-facts/change"),
        )
        .unwrap();
    session.execute(&rename).unwrap();
    assert!(quest_facts::verify(session.head(), &facts, &[id("quest")]).is_err());
}

fn blocked_quest_fixture() -> (
    ZoneEditSession,
    GameplayDocument,
    forge_project::assistant::quest_repair::QuestStatusTarget,
) {
    use forge_gameplay::{Condition, DialogueEffect};
    use forge_project::assistant::quest_repair::QuestStatusTarget;
    let mut session = session();
    let mut content = addition();
    let flow = &mut content.narrative.as_mut().unwrap().quests[0];
    let mut third = flow.solutions[1].clone();
    third.id = id("third-solution");
    third.name = "Third".into();
    third.condition = Condition::All {
        conditions: vec![
            Condition::Quest {
                quest: id("quest"),
                status: QuestStatus::Active,
            },
            Condition::Always,
        ],
    };
    flow.solutions.push(third);
    let dialogue = content
        .dialogues
        .iter_mut()
        .find(|dialogue| dialogue.id == id("dialogue"))
        .unwrap();
    let mut choice = dialogue.nodes[0]
        .choices
        .iter()
        .find(|choice| choice.id == id("choice-reason"))
        .unwrap()
        .clone();
    choice.id = id("choice-third");
    choice.text = "Third".into();
    for effect in &mut choice.effects {
        if let DialogueEffect::CompleteQuestSolution { solution, .. } = effect {
            *solution = id("third-solution");
        }
    }
    dialogue.nodes[0].choices.push(choice);
    let scope = scope(&session, true);
    let add = plan(&scope, content)
        .compile(
            session.head(),
            &scope,
            CommandId::deterministic("quest-repair/create"),
        )
        .unwrap();
    session.execute(&add).unwrap();
    let mut blocked = session
        .head()
        .corrections
        .gameplay
        .as_deref()
        .unwrap()
        .clone();
    let solution = blocked.narrative.as_mut().unwrap().quests[0]
        .solutions
        .iter_mut()
        .find(|solution| solution.id == id("third-solution"))
        .unwrap();
    solution.condition = Condition::All {
        conditions: vec![
            Condition::Quest {
                quest: id("quest"),
                status: QuestStatus::Completed,
            },
            Condition::Always,
        ],
    };
    let request = session
        .head()
        .prepare_gameplay(
            Some(blocked.clone()),
            CommandId::deterministic("quest-repair/block"),
        )
        .unwrap();
    session.execute(&request).unwrap();
    let target = QuestStatusTarget {
        quest: id("quest"),
        solution: id("third-solution"),
        path: vec![0],
    };
    (session, blocked, target)
}

fn assert_three_playable_solutions(reopened: &ZoneEditSession) {
    use forge_gameplay::DialogueEffect;
    let document = reopened.head().corrections.gameplay.as_deref().unwrap();
    for chosen in [id("bring-proof"), id("reason"), id("third-solution")] {
        let mut game =
            GameSession::new(document.clone(), reopened.head().content_hash().unwrap()).unwrap();
        let quest = &document.quests[0];
        let accept = real_choice(
            document,
            quest.giver,
            |effect| matches!(effect, DialogueEffect::AcceptQuest { quest: id } if *id == quest.id),
        );
        real_action(&mut game, document, accept);
        if chosen == id("bring-proof") {
            real_action(
                &mut game,
                document,
                GameAction::Pickup {
                    object: id("pickup"),
                },
            );
        }
        if chosen == id("reason") {
            let witness = document.actor(id("witness")).unwrap();
            let listen = real_choice(document, witness.id, |effect| {
                matches!(effect, DialogueEffect::SetVariable { .. })
            });
            real_action(&mut game, document, listen);
        }
        let finish = real_choice(
            document,
            quest.giver,
            |effect| matches!(effect, DialogueEffect::CompleteQuestSolution { solution, .. } if *solution == chosen),
        );
        real_action(&mut game, document, finish);
        let bytes = game.save_bytes().unwrap();
        let resumed = GameSession::resume(
            document.clone(),
            reopened.head().content_hash().unwrap(),
            &bytes,
            false,
        )
        .unwrap();
        assert_eq!(resumed.quest_journal()[0].solution, Some(chosen));
    }
}

fn assert_quest_guide(guided: &mut forge_project::assistant::quest_facts::QuestFact) {
    use forge_project::assistant::quest_facts::{self, GuideObservation};
    assert_eq!(
        quest_facts::guide_observation(1, guided),
        Some(GuideObservation::MissingDistinctCosts)
    );
    guided.solutions[0].consume = vec![forge_gameplay::QuestConsumption {
        item: id("proof-a"),
        quantity: 1,
    }];
    guided.solutions[1].consume = vec![forge_gameplay::QuestConsumption {
        item: id("proof-b"),
        quantity: 1,
    }];
    assert_eq!(
        quest_facts::guide_observation(1, guided),
        Some(GuideObservation::DistinctCosts)
    );
    guided.solutions[1].consume[0].item = id("proof-a");
    assert_eq!(
        quest_facts::guide_observation(1, guided),
        Some(GuideObservation::MissingDistinctCosts)
    );
    guided.solutions[0].condition = forge_gameplay::Condition::Always;
    guided.solutions[1].condition = forge_gameplay::Condition::Always;
    assert_eq!(
        quest_facts::guide_observation(3, guided),
        Some(GuideObservation::MissingItemCondition)
    );
    guided.solutions[1].condition = forge_gameplay::Condition::HasItem {
        item: id("proof-b"),
        quantity: 1,
    };
    assert_eq!(
        quest_facts::guide_observation(3, guided),
        Some(GuideObservation::ItemCondition)
    );
    guided.solutions[0].condition = forge_gameplay::Condition::All {
        conditions: vec![
            forge_gameplay::Condition::HasItem {
                item: id("proof-a"),
                quantity: 1,
            },
            forge_gameplay::Condition::LacksItem {
                item: id("proof-b"),
            },
        ],
    };
    guided.solutions[1].condition = forge_gameplay::Condition::All {
        conditions: vec![
            forge_gameplay::Condition::HasItem {
                item: id("proof-b"),
                quantity: 1,
            },
            forge_gameplay::Condition::LacksItem {
                item: id("proof-a"),
            },
        ],
    };
    assert_eq!(
        quest_facts::guide_observation(3, guided),
        Some(GuideObservation::ExclusiveItemConditions)
    );
    assert_eq!(quest_facts::guide_observation(4, guided), None);
}
