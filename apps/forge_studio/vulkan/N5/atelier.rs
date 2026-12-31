//! N5 only. Documents stay engine-neutral. The active renderer owns previews.
use super::*;
use forge_project::zone_authoring::session::ZoneAction;
use forge_world::{
    placement_axis, placement_pivot, placement_rotation,
    placement_transform::{self, Axis, RotationSpace},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

use forge_engine::authoring_buildings::BuildingPartIdentity;
#[cfg(batch)]
#[path = "../N7/batch.rs"]
mod batch;
#[path = "check.rs"]
mod check;
#[path = "surface.rs"]
mod surface;
#[cfg(scene)]
#[path = "../N6/tree.rs"]
mod tree;
use surface::{History, Surface};

#[derive(Default)]
pub(super) struct Atelier {
    group: BTreeSet<EntityId>,
    mode: Mode,
    drag: Option<Drag>,
    last: String,
    history: History,
    incoming: Option<History>,
    clean: Option<ContentHash>,
    surface: Surface,
    baseline: Vec<Vec3>,
    #[cfg(batch)]
    batch: batch::Batch,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Mode {
    #[default]
    Move,
    Rotate,
    Scale,
}
fn point(v: Vec3) -> Point {
    Point::new(v.x, v.y, v.z)
}
fn basis(a: Axis) -> Vec3 {
    match a {
        Axis::X => Vec3::X,
        Axis::Y => Vec3::Y,
        Axis::Z => Vec3::Z,
    }
}
fn axis(key: &str) -> Answer<Axis> {
    match key {
        "x" => Ok(Axis::X),
        "y" => Ok(Axis::Y),
        "z" => Ok(Axis::Z),
        _ => Err("Axe inconnu.".into()),
    }
}
fn view(w: &mut World) -> Answer<(Camera, GlobalTransform)> {
    let (c, t) = w
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(w)
        .map_err(err)?;
    Ok((c.clone(), *t))
}
fn uv(cam: &Camera, t: &GlobalTransform, p: Vec3) -> Option<Vec2> {
    let v = cam.world_to_viewport(t, p).ok()? / cam.logical_viewport_size()?;
    v.is_finite().then_some(v)
}
fn axis_value(
    cam: &Camera,
    t: &GlobalTransform,
    pivot: Vec3,
    mode: Mode,
    a: Axis,
    mouse: Vec2,
) -> Answer<f32> {
    let size = cam.logical_viewport_size().ok_or("Vue indisponible.")?;
    let ray = cam.viewport_to_world(t, mouse * size).map_err(err)?;
    let (o, d) = (point(ray.origin), point(ray.direction.as_vec3()));
    let origin = point(pivot);
    match mode {
        Mode::Move => placement_axis::ray_parameter(origin, a, o, d),
        Mode::Rotate => placement_rotation::ray_angle(origin, a, o, d),
        Mode::Scale => Ok(
            (mouse * size - cam.world_to_viewport(t, pivot).map_err(err)?)
                .length()
                .max(1.),
        ),
    }
    .map_err(|_| "Tournez légèrement la caméra pour saisir cet axe.".into())
}
#[derive(Clone, Copy)]
struct Delta {
    center: Vec3,
    axis: Axis,
    mode: Mode,
    value: f32,
}
impl Delta {
    fn transform(self, t: forge_core::Transform) -> Answer<forge_core::Transform> {
        match self.mode {
            Mode::Move => placement_axis::translate(t, self.axis, self.value),
            Mode::Rotate => placement_pivot::rotate_about(
                t,
                self.axis,
                self.value,
                RotationSpace::World,
                point(self.center),
            ),
            Mode::Scale => {
                let mut out = placement_transform::set_scale(t, point(pos(t.scale) * self.value))?;
                out.translation_m =
                    point(self.center + (pos(t.translation_m) - self.center) * self.value);
                Ok(out)
            }
        }
    }
    fn preview(self, mut t: Transform) -> Transform {
        match self.mode {
            Mode::Move => t.translation += basis(self.axis) * self.value,
            Mode::Rotate => t.rotate_around(
                self.center,
                Quat::from_axis_angle(basis(self.axis), self.value.to_radians()),
            ),
            Mode::Scale => {
                t.scale *= self.value;
                t.translation = self.center + (t.translation - self.center) * self.value;
            }
        }
        t
    }
}
struct Drag {
    start: f32,
    delta: Delta,
    initial: Vec<(Entity, Transform)>,
    moved: bool,
}
impl Drag {
    fn reset(&self, w: &mut World) {
        for &(id, t) in &self.initial {
            if let Some(mut target) = w.get_mut::<Transform>(id) {
                *target = t
            }
        }
    }
}
impl Editor {
    fn chosen(&self, id: EntityId) -> bool {
        self.selected == Some(id) || self.atelier.group.contains(&id)
    }
    fn selected_ids(&self) -> BTreeSet<EntityId> {
        self.atelier
            .group
            .iter()
            .copied()
            .chain(self.selected)
            .collect()
    }
    fn locked(&self) -> bool {
        let h = self.session.head();
        objects(h).iter().any(|t| self.chosen(t.id) && t.locked)
            || buildings(h).iter().any(|t| self.chosen(t.id) && t.locked)
    }
    fn center_of(&self, id: EntityId, base: Vec3, size: Vec3) -> Vec3 {
        let up = objects(self.session.head())
            .iter()
            .find(|p| p.id == id)
            .map_or(Vec3::Y, |p| render_pose(p).rotation * Vec3::Y);
        base + up * size.y / 2.
    }
    fn pivot(&self) -> Option<Vec3> {
        let (center, count) = items(self.session.head(), &self.sizes)
            .filter(|i| self.chosen(i.0))
            .fold((Vec3::ZERO, 0u32), |(p, n), (id, _, v, _, size)| {
                (p + self.center_of(id, v, size), n + 1)
            });
        (count > 0).then(|| center / count as f32)
    }
    fn choose_many(&mut self, ids: BTreeSet<EntityId>) {
        self.cancel_surface();
        self.selected = ids.last().copied();
        self.atelier.group = ids;
        self.message = match self.atelier.group.len() {
            0 => "Sélection effacée".into(),
            1 => "Élément sélectionné".into(),
            n => format!("{n} éléments sélectionnés"),
        };
        self.refresh = true;
    }
    fn selection(&mut self, w: &mut World, cmd: &str) -> Answer<()> {
        let mut args = cmd.split_whitespace();
        let kind = args.next().ok_or("Action absente.")?;
        let mut ids = self.selected_ids();
        let h = self.session.head();
        match kind {
            "all" => ids = items(h, &self.sizes).map(|i| i.0).collect(),
            "clear" => ids.clear(),
            "box" => {
                let (cam, t) = view(w)?;
                let v = numbers(cmd.strip_prefix("box ").ok_or("Cadre vide.")?)?;
                let [x, y, a, b, add] = v[..] else {
                    return Err("Cadre invalide.".into());
                };
                let lo = Vec2::new(x.min(a), y.min(b));
                let hi = Vec2::new(x.max(a), y.max(b));
                if add == 0. {
                    ids.clear();
                }
                for (id, _, p, _, size) in items(h, &self.sizes) {
                    if let Some(q) = uv(&cam, &t, self.center_of(id, p, size))
                        && q.cmpge(lo).all()
                        && q.cmple(hi).all()
                    {
                        ids.insert(id);
                    }
                }
            }
            _ => {
                let target = if kind == "plus" {
                    let [x, y] = numbers(cmd.strip_prefix("plus ").ok_or("Point absent.")?)?[..]
                    else {
                        return Err("Point invalide.".into());
                    };
                    pick(w, h, &self.sizes, Vec2::new(x, y))?
                } else {
                    items(h, &self.sizes)
                        .nth(
                            args.next()
                                .and_then(|n| n.parse().ok())
                                .ok_or("Élément absent.")?,
                        )
                        .map(|i| i.0)
                };
                if let Some(id) = target
                    && !ids.remove(&id)
                {
                    ids.insert(id);
                }
            }
        }
        self.choose_many(ids);
        Ok(())
    }
    fn begin_drag(&mut self, w: &mut World, cmd: &str) -> Answer<()> {
        if self.locked() {
            return Err("Déverrouillez la sélection avant de la déplacer.".into());
        }
        let (key, coords) = cmd.split_once(' ').ok_or("Axe absent.")?;
        let a = axis(key)?;
        if self.atelier.mode == Mode::Rotate
            && !matches!(a, Axis::Y)
            && buildings(self.session.head())
                .iter()
                .any(|b| self.chosen(b.id))
        {
            return Err("Une maison doit rester verticale.".into());
        }
        let [x, y] = numbers(coords)?[..] else {
            return Err("Point absent.".into());
        };
        let center = self.pivot().ok_or("Sélectionnez un objet.")?;
        let (cam, t) = view(w)?;
        let start = axis_value(&cam, &t, center, self.atelier.mode, a, Vec2::new(x, y))?;
        let mut initial = vec![];
        for (id, entity, _) in &self.instances {
            if self.chosen(*id) {
                initial.push((
                    *entity,
                    *w.get::<Transform>(*entity).ok_or("Objet absent.")?,
                ))
            }
        }
        for (e, b, t) in w
            .query::<(Entity, &BuildingPartIdentity, &Transform)>()
            .iter(w)
        {
            if self.chosen(b.building) {
                initial.push((e, *t))
            }
        }
        self.atelier.drag = Some(Drag {
            start,
            initial,
            delta: Delta {
                center,
                axis: a,
                mode: self.atelier.mode,
                value: if self.atelier.mode == Mode::Scale {
                    1.
                } else {
                    0.
                },
            },
            moved: false,
        });
        Ok(())
    }
    fn update_drag(&mut self, w: &mut World, coords: &str) -> Answer<()> {
        let [x, y, snap] = numbers(coords)?[..] else {
            return Err("Trajectoire invalide.".into());
        };
        let Some(drag) = self.atelier.drag.as_mut() else {
            return Ok(());
        };
        let (cam, t) = view(w)?;
        let d = &mut drag.delta;
        let next = axis_value(&cam, &t, d.center, d.mode, d.axis, Vec2::new(x, y))?;
        d.value = match d.mode {
            Mode::Move => {
                if snap > 0. {
                    ((next - drag.start) / snap).round() * snap
                } else {
                    next - drag.start
                }
            }
            Mode::Rotate => placement_rotation::snap_degrees(
                placement_rotation::delta_degrees(drag.start, next)?,
                (snap > 0.).then_some(15.),
            )?,
            Mode::Scale => {
                let ratio = (next / drag.start).clamp(0.05, 20.);
                if snap > 0. {
                    ((ratio * 10.).round() / 10.).max(0.1)
                } else {
                    ratio
                }
            }
        };
        drag.moved = if d.mode == Mode::Scale {
            (d.value - 1.).abs() > 0.0001
        } else {
            d.value.abs() > 0.0001
        };
        for &(e, initial) in &drag.initial {
            if let Some(mut t) = w.get_mut::<Transform>(e) {
                *t = d.preview(initial);
            }
        }
        Ok(())
    }
    pub(super) fn cancel_drag(&mut self, w: &mut World) {
        if let Some(d) = self.atelier.drag.take() {
            d.reset(w);
        }
    }
    fn commit_group(
        &mut self,
        w: &mut World,
        c: CommandId,
        change: Option<Delta>,
        op: &str,
    ) -> Answer<()> {
        let h = self.session.head();
        if self.selected.is_none() {
            return Err("Sélectionnez un élément.".into());
        }
        let mut corrections = h.corrections.clone();
        let locked = self.locked();
        if locked && op != "lock" {
            return Err("La sélection contient un élément verrouillé.".into());
        }
        if let Some(list) = corrections.placements.as_mut() {
            if op == "delete" {
                list.retain(|p| !self.chosen(p.id));
            }
            for t in list.iter_mut().filter(|t| self.chosen(t.id)) {
                if op == "lock" {
                    t.locked = !locked
                }
                if let Some(d) = change {
                    t.transform = d.transform(t.transform)?;
                }
            }
            if list.is_empty() {
                corrections.placements = None;
            }
        }
        if let Some(list) = corrections.buildings.as_mut() {
            if op == "delete" {
                list.retain(|p| !self.chosen(p.id));
            }
            for b in list.iter_mut().filter(|b| self.chosen(b.id)) {
                if op == "lock" {
                    b.locked = !locked
                }
                if let Some(d) = change {
                    b.origin_m = d
                        .transform(forge_core::Transform::from_translation(b.origin_m))?
                        .translation_m;
                    match d.mode {
                        Mode::Move => (),
                        Mode::Rotate => b.yaw_degrees = (b.yaw_degrees + d.value).rem_euclid(360.),
                        Mode::Scale => {
                            b.dimensions.width_m *= d.value;
                            b.dimensions.depth_m *= d.value;
                            b.dimensions.clear_height_m *= d.value;
                            b.dimensions.door_offset_x_m *= d.value;
                        }
                    }
                }
            }
            if list.is_empty() {
                corrections.buildings = None;
            }
        }
        let request = ZoneRequest {
            command_id: c,
            expected_revision: h.revision,
            expected_hash: h.content_hash()?,
            action: ZoneAction::edit(corrections),
        };
        self.apply(
            w,
            Change::Edit(request),
            self.selected,
            match op {
                "lock" => "Verrouillage modifié",
                "delete" => "Sélection retirée",
                _ => "Transformation appliquée",
            },
        )
    }
    pub(super) fn single_selection(&mut self) {
        self.atelier.group.clear();
        self.cancel_surface();
    }
    pub(super) fn gesture(&mut self, w: &mut World, cmd: &str, c: CommandId) -> Answer<()> {
        let (op, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
        match op {
            "mode3" => {
                self.cancel_drag(w);
                self.atelier.mode = match rest {
                    "turn" => Mode::Rotate,
                    "size" => Mode::Scale,
                    _ => Mode::Move,
                };
                Ok(())
            }
            "grab" => {
                self.cancel_drag(w);
                self.begin_drag(w, rest)
            }
            "slide" => {
                let result = self.update_drag(w, rest);
                if result.is_err() {
                    self.cancel_drag(w);
                }
                result
            }
            "cancel3" => {
                self.cancel_drag(w);
                self.cancel_surface();
                Ok(())
            }
            "release" => {
                if let Some(d) = self.atelier.drag.take() {
                    d.reset(w);
                    if d.moved {
                        #[cfg(batch)]
                        if let Some(surface) = self.atelier.batch.duplicate.take() {
                            return self.copy_slide(w, d.delta, surface);
                        }
                        return self.commit_group(w, c, Some(d.delta), op);
                    }
                }
                Ok(())
            }
            "lock" | "delete" => self.commit_group(w, c, None, op),
            "all" | "clear" | "plus" | "toggle" | "box" => self.selection(w, cmd),
            _ => self.surface_command(w, cmd, c),
        }
    }
    fn overlay(&self, w: &mut World) -> Answer<Value> {
        if !self.show_selection || self.selected.is_none() || self.locked() {
            return Ok(Value::Null);
        }
        let Some(mut pivot) = self.pivot() else {
            return Ok(Value::Null);
        };
        let mut value = String::new();
        if let Some(d) = &self.atelier.drag {
            let d = d.delta;
            value = match d.mode {
                Mode::Move => {
                    pivot += basis(d.axis) * d.value;
                    format!("{:+.2} m", d.value)
                }
                Mode::Rotate => format!("{:+.1}°", d.value),
                Mode::Scale => format!("× {:.2}", d.value),
            };
        }
        let (cam, t) = view(w)?;
        let Some(center) = uv(&cam, &t, pivot) else {
            return Ok(Value::Null);
        };
        let size = cam
            .logical_viewport_size()
            .ok_or("Dimensions de vue absentes.")?;
        let Some(side) = uv(&cam, &t, pivot + t.right().as_vec3()) else {
            return Ok(Value::Null);
        };
        let span = 112. / ((side - center) * size).length().max(0.01);
        let mut paths = Vec::new();
        let rotation = self.atelier.mode == Mode::Rotate;
        let upright = buildings(self.session.head())
            .iter()
            .any(|b| self.chosen(b.id));
        for (a, key, u, v) in [
            (Axis::X, "x", Vec3::Y, Vec3::Z),
            (Axis::Y, "y", Vec3::X, Vec3::Z),
            (Axis::Z, "z", Vec3::X, Vec3::Y),
        ] {
            let mut path = vec![];
            if rotation {
                if (upright && !matches!(a, Axis::Y))
                    || (pivot - t.translation())
                        .normalize_or_zero()
                        .dot(basis(a))
                        .abs()
                        < 0.07
                {
                    continue;
                }
                for i in 0..=64 {
                    let (s, c) = (std::f32::consts::TAU * i as f32 / 64.).sin_cos();
                    if let Some(p) = uv(&cam, &t, pivot + (u * c + v * s) * span) {
                        path.push(p.to_array())
                    }
                }
            } else if let Some(p) = uv(&cam, &t, pivot + basis(a) * span)
                && ((p - center) * size).length() > 22.
            {
                path.push(center.to_array());
                path.push(p.to_array());
            }
            if path.len() > 1 {
                paths.push(json!({"key":key,"points":path}));
            }
        }
        Ok(
            json!({"center":center.to_array(),"paths":paths,"value":value,"kind":match self.atelier.mode{Mode::Move=>"move",Mode::Rotate=>"turn",Mode::Scale=>"size"}}),
        )
    }
    pub(super) fn render_tools(&mut self, w: &mut World, web: &wry::WebView) -> Answer<()> {
        self.render_surface(w)?;
        let frame = self.overlay(w)?.to_string();
        if frame != self.atelier.last {
            web.evaluate_script(&format!("handles({frame})"))
                .map_err(err)?;
            self.atelier.last = frame;
        }
        Ok(())
    }
    pub(super) fn after_change(&mut self, open: bool) {
        if open {
            self.atelier.group.clear();
        }
        self.atelier
            .group
            .retain(|id| items(self.session.head(), &self.sizes).any(|i| i.0 == *id));
        if !self
            .selected
            .is_some_and(|id| self.atelier.group.contains(&id))
        {
            self.atelier.group.clear();
        }
        self.cancel_surface();
    }
    pub(super) fn decorate(&self, mut s: Value) -> Answer<String> {
        let hist = &self.atelier.history;
        s["undo"] = json!(hist.cursor > 0);
        s["redo"] = json!(hist.cursor < hist.events.len());
        s["dirty"] = json!(
            self.clean != self.session.head().content_hash()?
                || self.atelier.clean != hist.stamp()?
        );
        s["count"] = json!(self.selected_ids().len());
        s["locked"] = json!(self.locked());
        s["coat"] = json!(self.current_coat());
        s["paintable"] = json!(self.can_coat());
        s["buildings"] = json!(
            buildings(self.session.head())
                .iter()
                .any(|b| self.chosen(b.id))
        );
        for (row, item) in s["rows"]
            .as_array_mut()
            .ok_or("Sélection invalide.")?
            .iter_mut()
            .zip(items(self.session.head(), &self.sizes))
        {
            row["chosen"] = json!(self.chosen(item.0));
            #[cfg(scene)]
            {
                row["uid"] = json!(item.0);
            }
        }
        #[cfg(scene)]
        self.decorate_tree(&mut s);
        #[cfg(batch)]
        self.decorate_batch(&mut s);
        Ok(s.to_string())
    }
    pub(super) fn frame_outline(&self, mut gizmos: Gizmos) {
        #[cfg(batch)]
        self.draw_batch(&mut gizmos);
        if self.atelier.drag.is_some() {
            return;
        }
        for (id, _, at, yaw, size) in
            items(self.session.head(), &self.sizes).filter(|i| self.chosen(i.0))
        {
            let mut frame = Transform::from_translation(at + Vec3::Y * size.y / 2.)
                .with_rotation(Quat::from_rotation_y(yaw.to_radians()));
            if let Some(p) = objects(self.session.head()).iter().find(|p| p.id == id) {
                let t = render_pose(p);
                let (dims, base) = self.sizes[&pin(p)];
                frame.rotation = t.rotation;
                frame.translation = t.transform_point(base + Vec3::Y * dims.y / 2.);
            }
            frame.scale = size + Vec3::splat(0.06);
            gizmos.cube(frame, Color::srgb(1., 0.78, 0.31));
        }
    }
}
pub(super) fn install(app: &mut App) {
    app.add_plugins(forge_engine::source_fragment::SourceFragmentPlugin);
}
