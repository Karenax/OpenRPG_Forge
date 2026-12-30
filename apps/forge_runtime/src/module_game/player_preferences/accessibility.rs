//! Keep the keyboard row and the native accessibility focus together.
//!
//! The primary window is the default input target, but it does not carry an
//! `AccessibilityNode`. Bevy skips its tree update if that entity holds focus.
//! While F3 is open the focused button must be a real node in the tree.
use super::{Header, Line, Settings, Status};
use bevy::{
    a11y::AccessibilityNode,
    input_focus::{FocusCause, InputFocus},
    prelude::*,
};

#[derive(Default)]
pub(super) struct MenuFocus {
    active: bool,
    previous: Option<Entity>,
}

type Controls<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut AccessibilityNode,
        Option<&'static Line>,
        Option<&'static Text>,
    ),
    Or<(With<Line>, With<Header>, With<Status>)>,
>;

#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
pub(super) fn sync(
    state: Res<Settings>,
    mut controls: Controls,
    mut focus: ResMut<InputFocus>,
    mut menu: Local<MenuFocus>,
    other_nodes: Query<(), (With<AccessibilityNode>, Without<Line>)>,
) {
    if !state.is_changed() {
        return;
    }
    let mut selected = None;
    let mut owns_focus = false;
    let status = state.status.text(&state.draft.audio.language);
    for (entity, mut node, line, text) in &mut controls {
        owns_focus |= focus.get() == Some(entity);
        if !state.open || text.is_some_and(|text| text.0.is_empty()) {
            if !node.is_hidden() {
                node.set_hidden();
            }
            continue;
        }
        if node.is_hidden() {
            node.clear_hidden();
        }
        if let Some(line) = line {
            if line.0 == state.row {
                selected = Some(entity);
                if !status.is_empty() {
                    if node.description() != Some(status.as_str()) {
                        node.set_description(status.clone());
                    }
                    continue;
                }
            }
            if node.description().is_some() {
                node.clear_description();
            }
        } else if let Some(text) = text
            && node.value() != Some(text.0.as_str())
        {
            node.set_value(text.0.clone());
        }
    }
    if let Some(button) = selected {
        if !menu.active {
            menu.previous = focus.get().filter(|entity| other_nodes.contains(*entity));
            menu.active = true;
        }
        if focus.get() != Some(button) {
            focus.set(button, FocusCause::Navigated);
        }
    } else if menu.active {
        if owns_focus {
            if let Some(previous) = menu.previous.filter(|entity| other_nodes.contains(*entity)) {
                focus.set(previous, FocusCause::Navigated);
            } else {
                // With no focus Bevy dispatches to the primary window and can
                // still publish the tree that hides the closed settings.
                focus.clear();
            }
        }
        *menu = MenuFocus::default();
    }
}

#[cfg(test)]
mod tests {
    use super::super::PreferenceStatus;
    use super::*;
    use forge_core::player_preferences::PlayerPreferences;

    #[test]
    fn row_and_conflict_are_exposed_only_while_open_and_focus_returns() {
        let mut app = App::new();
        let original = app.world_mut().spawn(AccessibilityNode::default()).id();
        let one = app
            .world_mut()
            .spawn((Line(0), AccessibilityNode::default()))
            .id();
        let two = app
            .world_mut()
            .spawn((Line(1), AccessibilityNode::default()))
            .id();
        let message = app
            .world_mut()
            .spawn((Status, Text::new(""), AccessibilityNode::default()))
            .id();
        let mut state = Settings::new(
            std::env::temp_dir().join(format!("forge-keyboard-focus-{}", std::process::id())),
            PlayerPreferences::default(),
        );
        state.open = false;
        app.insert_resource(InputFocus::from_entity(original))
            .insert_resource(state)
            .add_systems(Update, sync);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(original));
        assert!(
            app.world()
                .get::<AccessibilityNode>(one)
                .unwrap()
                .is_hidden()
        );
        app.world_mut().resource_mut::<Settings>().open = true;
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(one));
        assert!(
            !app.world()
                .get::<AccessibilityNode>(two)
                .unwrap()
                .is_hidden()
        );
        assert!(
            app.world()
                .get::<AccessibilityNode>(message)
                .unwrap()
                .is_hidden()
        );
        {
            let mut s = app.world_mut().resource_mut::<Settings>();
            s.row = 1;
            s.status = PreferenceStatus::SaveFailed(
                "Chaque déplacement doit avoir une touche différente.".into(),
            );
            s.draft.audio.language = "en".into();
        }
        app.world_mut().get_mut::<Text>(message).unwrap().0 = "Conflict".into();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(two));
        let node = app.world().get::<AccessibilityNode>(two).unwrap();
        assert!(node.description().unwrap().contains("different key"));
        assert_eq!(
            app.world()
                .get::<AccessibilityNode>(message)
                .unwrap()
                .value(),
            Some("Conflict")
        );
        app.world_mut().resource_mut::<Settings>().open = false;
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(original));
        for id in [one, two, message] {
            assert!(
                app.world()
                    .get::<AccessibilityNode>(id)
                    .unwrap()
                    .is_hidden()
            );
        }
        let window = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(window, FocusCause::Navigated);
        app.world_mut().resource_mut::<Settings>().open = true;
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(two));
        app.world_mut().resource_mut::<Settings>().open = false;
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
    }
}
