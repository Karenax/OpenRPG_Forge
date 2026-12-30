//! Reviewed optional visual contact markers; never changes the gameplay gesture.
use super::{Edit, GameplayVisualBinding};
use forge_core::{CommandId, EntityId, Vec3};
use forge_project::{
    authoring::{AuthoringRequest, AuthoringState},
    module_gameplay_visuals::{VisualContactAnchor, VisualContactAnchorKind},
};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Hand,
    Handle,
}

#[derive(Clone)]
struct Draft {
    path: String,
    x: String,
    y: String,
    z: String,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            path: String::new(),
            x: "0".into(),
            y: "0".into(),
            z: "0".into(),
        }
    }
}

#[component]
pub(super) fn ContactControls(
    state: RwSignal<Option<AuthoringState>>,
    selected: RwSignal<String>,
    current: Memo<Option<GameplayVisualBinding>>,
    send: Callback<Edit>,
) -> impl IntoView {
    let draft = RwSignal::new(Draft::default());
    let role = Memo::new(move |_| {
        let head = state.get()?.zone_head?;
        let doc = head.corrections.gameplay?;
        let id = selected.get().parse::<EntityId>().ok()?;
        if doc.actor(id).is_some() {
            Some(Role::Hand)
        } else if doc
            .object(id)
            .is_some_and(|object| matches!(object.kind, forge_gameplay::ObjectKind::Door { .. }))
        {
            Some(Role::Handle)
        } else {
            None
        }
    });
    Effect::new(move |_| {
        let value = current.get().and_then(|binding| binding.contact_anchor);
        let mut next = Draft::default();
        if let Some(value) = value {
            let (path, offset) = match value.anchor {
                VisualContactAnchorKind::Hand {
                    joint_path,
                    local_offset_m,
                } => (joint_path.join("/"), local_offset_m),
                VisualContactAnchorKind::Handle { local_offset_m } => {
                    (String::new(), local_offset_m)
                }
            };
            next.path = path;
            next.x = offset.x.to_string();
            next.y = offset.y.to_string();
            next.z = offset.z.to_string();
        }
        draft.set(next);
    });
    view! {
        <Show when=move || role.get().is_some()>
            <details><summary>"Repère de contact"</summary>
                <p>{move || if role.get() == Some(Role::Hand) { "Le repère est relatif à la main du modèle." } else { "Le repère est relatif au corps de la porte." }}</p>
                {move || (role.get() == Some(Role::Hand)).then(|| view! {
                    <label>"Chemin de l’articulation"<input maxlength="2063" prop:value=move || draft.get().path on:input=move |event| draft.update(|d| d.path=event_target_value(&event))/></label>
                })}
                <label>"Décalage X (m)"<input type="number" step="any" min="-10" max="10" prop:value=move || draft.get().x on:input=move |event| draft.update(|d| d.x=event_target_value(&event))/></label>
                <label>"Décalage Y (m)"<input type="number" step="any" min="-10" max="10" prop:value=move || draft.get().y on:input=move |event| draft.update(|d| d.y=event_target_value(&event))/></label>
                <label>"Décalage Z (m)"<input type="number" step="any" min="-10" max="10" prop:value=move || draft.get().z on:input=move |event| draft.update(|d| d.z=event_target_value(&event))/></label>
                <button type="button" on:click=move |_| send.run(prepare(state.get_untracked(), &selected.get_untracked(), role.get_untracked(), Some(&draft.get_untracked())))>"Examiner ce repère"</button>
                <button type="button" disabled=move || current.get().is_none_or(|binding| binding.contact_anchor.is_none()) on:click=move |_| send.run(prepare(state.get_untracked(), &selected.get_untracked(), role.get_untracked(), None))>"Examiner le retrait du repère"</button>
            </details>
        </Show>
    }
}

fn anchor(role: Role, draft: &Draft) -> Result<VisualContactAnchor, String> {
    let number = |value: &str| {
        value
            .parse::<f32>()
            .map_err(|_| "Indiquer les trois décalages.".to_owned())
    };
    let offset = Vec3::new(number(&draft.x)?, number(&draft.y)?, number(&draft.z)?);
    let anchor = match role {
        Role::Hand => VisualContactAnchorKind::Hand {
            joint_path: draft.path.split('/').map(str::to_owned).collect(),
            local_offset_m: offset,
        },
        Role::Handle => VisualContactAnchorKind::Handle {
            local_offset_m: offset,
        },
    };
    let result = VisualContactAnchor { version: 1, anchor };
    result.validate()?;
    Ok(result)
}

fn prepare(
    state: Option<AuthoringState>,
    selected: &str,
    role: Option<Role>,
    draft: Option<&Draft>,
) -> Edit {
    let state = state.ok_or("Ouvrir une zone.")?;
    if state.playtest_hash.is_some() {
        return Err("Revenir à l’édition avant de changer un repère.".into());
    }
    let head = state.zone_head.ok_or("Ouvrir une zone.")?;
    let entity = selected
        .parse::<EntityId>()
        .map_err(|_| "Choisir un personnage ou une porte.")?;
    let role = role.ok_or("Choisir un personnage ou une porte.")?;
    let mut bindings = head
        .corrections
        .gameplay_visuals
        .clone()
        .ok_or("Attribuer d’abord un modèle.")?;
    let binding = bindings
        .iter_mut()
        .find(|binding| binding.entity_id == entity)
        .ok_or("Attribuer d’abord un modèle.")?;
    binding.contact_anchor = draft.map(|draft| anchor(role, draft)).transpose()?;
    let key = serde_json::to_string(&(head.content_hash()?, entity, &binding.contact_anchor))
        .map_err(|error| error.to_string())?;
    let pins = bindings
        .iter()
        .map(|binding| binding.asset)
        .collect::<Vec<_>>();
    Ok(AuthoringRequest::PreviewZone {
        request: head.prepare_gameplay_visuals(
            Some(bindings),
            &pins,
            CommandId::deterministic(format!("visual-contact/{key}")),
        )?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchor_input_requires_a_bounded_joint_and_finite_offset() {
        let valid = Draft {
            path: "Root/Hand".into(),
            ..Draft::default()
        };
        assert!(anchor(Role::Hand, &valid).is_ok());
        assert!(
            anchor(
                Role::Hand,
                &Draft {
                    path: "Root//Hand".into(),
                    ..valid.clone()
                }
            )
            .is_err()
        );
        assert!(
            anchor(
                Role::Handle,
                &Draft {
                    x: "NaN".into(),
                    ..valid.clone()
                }
            )
            .is_err()
        );
        assert!(
            anchor(
                Role::Handle,
                &Draft {
                    x: "11".into(),
                    ..valid
                }
            )
            .is_err()
        );
    }
}
