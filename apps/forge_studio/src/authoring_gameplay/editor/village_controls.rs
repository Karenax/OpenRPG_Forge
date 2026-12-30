//! Resident policies are edited only through the ordinary gameplay preview.
mod trial;
use super::{Edit, draft, edit, id};
use forge_core::EntityId;
use forge_gameplay::{
    ActorRole, CreatorSurface, FactAccess, GameplayDocument, TransferDirection, VillageDefinition,
    VillageGoal, VillageWork, Villager,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;
use std::fmt::Write as _;

type State = RwSignal<Option<AuthoringState>>;
type Text = RwSignal<String>;

fn document(state: State) -> Option<GameplayDocument> {
    state.get()?.zone_head?.corrections.gameplay.map(|d| *d)
}

fn optional(value: Text) -> Result<Option<EntityId>, String> {
    let value = value.get_untracked();
    (!value.is_empty()).then(|| id(&value)).transpose()
}

fn label(access: FactAccess) -> &'static str {
    match access {
        FactAccess::Forbidden => "Ignorer",
        FactAccess::Secret => "Garder pour soi",
        FactAccess::Witness => "Raconter ce qu’on a vu",
        FactAccess::Shared => "Partager aussi par rumeur",
    }
}

fn access(value: Text) -> Result<FactAccess, String> {
    [
        FactAccess::Forbidden,
        FactAccess::Secret,
        FactAccess::Witness,
        FactAccess::Shared,
    ]
    .into_iter()
    .find(|mode| label(*mode) == value.get_untracked())
    .ok_or_else(|| "Choisir qui peut connaître le fait.".into())
}

fn goal_name(goal: VillageGoal) -> &'static str {
    match goal {
        VillageGoal::Observe => "Observer",
        VillageGoal::Guard => "Protéger le coffre",
        VillageGoal::Mediate => "Aider à la restitution",
    }
}

fn units(field: Text, caption: &str) -> Result<u16, String> {
    field
        .get_untracked()
        .trim()
        .parse()
        .map_err(|_| format!("{caption} doit être un nombre entier positif ou nul."))
}

#[derive(Clone, Copy)]
struct Form {
    selected: Text,
    chest: Text,
    resource: Text,
    seed: Text,
    goal: Text,
    taking: Text,
    returning: Text,
    range: Text,
    retention: Text,
    informant: Text,
    delay: Text,
    line: Text,
    working: RwSignal<bool>,
    occupation: Text,
    hour: Text,
    stock: Text,
    reserve: Text,
    produced: Text,
    needed: Text,
    delivered: Text,
    customer: Text,
}

impl Form {
    fn new() -> Self {
        let field = || RwSignal::new(String::new());
        Self {
            selected: field(),
            chest: field(),
            resource: field(),
            seed: field(),
            goal: field(),
            taking: field(),
            returning: field(),
            range: field(),
            retention: field(),
            informant: field(),
            delay: field(),
            line: field(),
            working: RwSignal::new(false),
            occupation: field(),
            hour: field(),
            stock: field(),
            reserve: field(),
            produced: field(),
            needed: field(),
            delivered: field(),
            customer: field(),
        }
    }

    fn fields(self) -> Vec<draft::Field> {
        let mut fields: Vec<_> = [
            self.chest,
            self.resource,
            self.seed,
            self.goal,
            self.taking,
            self.returning,
            self.range,
            self.retention,
            self.informant,
            self.delay,
            self.line,
            self.occupation,
            self.hour,
            self.stock,
            self.reserve,
            self.produced,
            self.needed,
            self.delivered,
            self.customer,
        ]
        .into_iter()
        .map(draft::Field::new)
        .collect();
        fields.push(draft::Field::new(self.working));
        fields
    }

    fn load(self, doc: Option<&GameplayDocument>) {
        let village = doc.and_then(GameplayDocument::village);
        let selected = id(&self.selected.get_untracked()).ok();
        let data = village
            .and_then(|v| v.residents.get(&selected?))
            .cloned()
            .unwrap_or_default();
        let show = |value: Option<EntityId>| value.map_or_else(String::new, |v| v.to_string());
        self.chest.set(show(village.map(|v| v.container)));
        self.resource.set(show(village.map(|v| v.resource)));
        self.seed.set(village.map_or(1, |v| v.seed).to_string());
        self.goal.set(goal_name(data.goal).into());
        self.taking.set(label(data.taking).into());
        self.returning.set(label(data.returning).into());
        self.range.set(data.range_m.to_string());
        self.retention.set(data.remember_minutes.to_string());
        self.informant.set(show(data.hears_from));
        self.delay.set(data.rumour_delay_minutes.to_string());
        self.line.set(data.protected_line.unwrap_or_default());
        let job = data.work.as_ref();
        self.working.set(job.is_some());
        self.occupation
            .set(job.map(|j| j.occupation.clone()).unwrap_or_default());
        self.hour.set(job.map_or(9, |j| j.hour).to_string());
        self.stock.set(job.map_or(0, |j| j.initial).to_string());
        self.reserve
            .set(job.map_or(0, |j| j.quest_reserve).to_string());
        self.produced.set(job.map_or(1, |j| j.produce).to_string());
        self.needed.set(job.map_or(1, |j| j.need).to_string());
        self.delivered.set(job.map_or(0, |j| j.deliver).to_string());
        self.customer.set(show(job.and_then(|j| j.customer)));
    }

    fn work(self) -> Result<Option<VillageWork>, String> {
        if !self.working.get_untracked() {
            return Ok(None);
        }
        let occupation = self.occupation.get_untracked().trim().to_owned();
        if occupation.is_empty() || occupation.len() > 64 {
            return Err("Indiquer un métier court.".into());
        }
        let job = VillageWork {
            occupation,
            hour: self
                .hour
                .get_untracked()
                .parse()
                .ok()
                .filter(|h: &u8| *h < 21)
                .ok_or("Choisir une heure entre 0 et 20 h.")?,
            initial: units(self.stock, "Le stock")?,
            quest_reserve: units(self.reserve, "La réserve")?,
            produce: units(self.produced, "La production")?,
            need: units(self.needed, "La consommation")?,
            deliver: units(self.delivered, "La livraison")?,
            customer: optional(self.customer)?,
        };
        if job.initial < job.quest_reserve {
            return Err("La réserve dépasse le stock de départ.".into());
        }
        if job.deliver > job.produce {
            return Err("La livraison dépasse la production du jour.".into());
        }
        if (job.deliver > 0) != job.customer.is_some() {
            return Err("Associer chaque livraison à un destinataire qui exerce un métier.".into());
        }
        Ok(Some(job))
    }

    fn resident(self) -> Result<Villager, String> {
        let goal = [
            VillageGoal::Observe,
            VillageGoal::Guard,
            VillageGoal::Mediate,
        ]
        .into_iter()
        .find(|goal| goal_name(*goal) == self.goal.get_untracked())
        .ok_or("Choisir un objectif.")?;
        let text = self.line.get_untracked().trim().to_owned();
        if text.len() > 240 {
            return Err("Raccourcir la réplique protégée.".into());
        }
        let resident = Villager {
            goal,
            taking: access(self.taking)?,
            returning: access(self.returning)?,
            range_m: units(self.range, "La portée")?,
            remember_minutes: units(self.retention, "La durée de mémoire")?,
            rumour_delay_minutes: units(self.delay, "Le délai")?,
            hears_from: optional(self.informant)?,
            protected_line: (!text.is_empty()).then_some(text),
            work: self.work()?,
        };
        if !(1..=50).contains(&resident.range_m) {
            return Err("Choisir une portée entre 1 et 50 m.".into());
        }
        if !(1..=10080).contains(&resident.remember_minutes)
            || !(1..=10080).contains(&resident.rumour_delay_minutes)
        {
            return Err("La durée du souvenir et le délai vont de 1 minute à 7 jours.".into());
        }
        Ok(resident)
    }

    fn candidate(self, doc: &GameplayDocument, remove: bool) -> Result<GameplayDocument, String> {
        let actor = id(&self.selected.get_untracked()).map_err(|_| "Choisir un habitant.")?;
        let mut residents = doc
            .village()
            .map(|v| v.residents.clone())
            .unwrap_or_default();
        let village = if remove {
            if residents.remove(&actor).is_none() {
                return Err("Cet habitant n’a pas de fiche.".into());
            }
            if residents.values().any(|r| {
                r.hears_from == Some(actor)
                    || r.work
                        .as_ref()
                        .is_some_and(|job| job.customer == Some(actor))
            }) {
                return Err(
                    "Choisir d’abord une autre source de rumeur ou un autre destinataire.".into(),
                );
            }
            if residents.is_empty() {
                None
            } else {
                doc.village().map(|v| VillageDefinition {
                    residents,
                    ..v.clone()
                })
            }
        } else {
            let resource =
                id(&self.resource.get_untracked()).map_err(|_| "Choisir une ressource.")?;
            let container = id(&self.chest.get_untracked()).map_err(|_| "Choisir un coffre.")?;
            if !doc
                .container_definition(container)
                .is_some_and(|c| c.accepts(resource))
            {
                return Err("Ce coffre n’accepte pas cette ressource.".into());
            }
            residents.insert(actor, self.resident()?);
            Some(VillageDefinition {
                version: 1,
                residents,
                resource,
                container,
                seed: self
                    .seed
                    .get_untracked()
                    .trim()
                    .parse()
                    .map_err(|_| "Indiquer une graine entière positive ou nulle.")?,
            })
        };
        doc.with_village(village).map_err(|_| {
            "Vérifier le métier des destinataires et les liens entre habitants.".into()
        })
    }

    fn preview(self, state: State, remove: bool) -> Edit {
        edit(state.get_untracked(), move |_, doc| {
            *doc = self.candidate(doc, remove)?;
            Ok(())
        })
    }
}
fn places(state: State, chest: bool) -> impl IntoView {
    let rows = document(state)
        .map(|d| {
            if chest {
                d.objects
                    .iter()
                    .filter(|o| d.container_definition(o.id).is_some())
                    .map(|o| (o.id, o.name.clone()))
                    .collect::<Vec<_>>()
            } else {
                d.items.into_iter().map(|o| (o.id, o.name)).collect()
            }
        })
        .unwrap_or_default();
    rows.into_iter()
        .map(|(key, name)| view! {<option value=key.to_string()>{name}</option>})
        .collect_view()
}

fn people(state: State, excluded: Option<EntityId>, jobs_only: bool) -> impl IntoView {
    let data = document(state);
    let residents = data.as_ref().and_then(GameplayDocument::village);
    data.as_ref()
        .into_iter()
        .flat_map(|doc| doc.actors.iter())
        .filter(|a| {
            if a.role != ActorRole::Friendly || excluded == Some(a.id) {
                return false;
            }
            if excluded.is_none() {
                return true;
            }
            residents
                .and_then(|v| v.residents.get(&a.id))
                .is_some_and(|p| !jobs_only || p.work.is_some())
        })
        .map(|a| {
            let key = a.id.to_string();
            let name = a.name.clone();
            view! {<option value=key>{name}</option>}
        })
        .collect_view()
}

fn integer(caption: &'static str, field: Text) -> impl IntoView {
    view! {<label>{caption}<input type="number" step="1" min="0" prop:value=move ||field.get()
    on:input=move |e|field.set(event_target_value(&e))/></label>}
}

fn policy(caption: &'static str, field: Text) -> impl IntoView {
    view! {<label>{caption}<select prop:value=move ||field.get() on:change=move |e|field.set(event_target_value(&e))>
        {[FactAccess::Forbidden, FactAccess::Secret, FactAccess::Witness, FactAccess::Shared].into_iter()
            .map(|mode|view! {<option value=label(mode)>{label(mode)}</option>}).collect_view()}
    </select></label>}
}

fn work_fields(state: State, form: Form) -> impl IntoView {
    view! {
        <label><input type="checkbox" prop:checked=move ||form.working.get()
            on:change=move |e|form.working.set(event_target_checked(&e))/>"Exercer un métier"</label>
        <Show when=move ||form.working.get()>
            <label>"Métier"<input maxlength="64" prop:value=move ||form.occupation.get()
                on:input=move |e|form.occupation.set(event_target_value(&e))/></label>
            {integer("Heure de production (0 à 20 h)", form.hour)}
            {integer("Stock initial", form.stock)}{integer("Réserve pour les quêtes", form.reserve)}
            {integer("Production par jour", form.produced)}{integer("Besoin par jour", form.needed)}
            <label>"Livraison à"<select prop:value=move ||form.customer.get()
                on:change=move |e|form.customer.set(event_target_value(&e))><option value="">"Personne"</option>
                {move ||people(state, id(&form.selected.get()).ok(), true)}
            </select></label>
            {integer("Unités livrées par jour", form.delivered)}
            <p>"À 21 h, les livraisons précèdent la consommation. Les stocks du village restent séparés de l’inventaire du joueur."</p>
        </Show>
    }
}

fn test_reaction(state: State, form: Form, direction: TransferDirection) -> Result<String, String> {
    let doc = document(state).ok_or("Ouvrir une zone.")?;
    let candidate = form.candidate(&doc, false)?;
    let selected = id(&form.selected.get_untracked())?;
    let Some(simulation) = candidate.simulation.as_ref() else {
        return Err("Activer la simulation.".into());
    };
    let village = candidate.village().ok_or("Choisir un habitant.")?;
    let resident = village
        .residents
        .get(&selected)
        .ok_or("Choisir un habitant.")?;
    let mut result = match resident.access(direction) {
        FactAccess::Forbidden => "Aucun souvenir. Cet habitant ignore ce fait.".to_string(),
        FactAccess::Secret => "Souvenir privé. L’habitant garde le silence.".to_string(),
        _ => resident
            .direct_reaction(direction)
            .map_or_else(String::new, |line| format!("Témoin direct · « {line} »")),
    };
    if let Some(stock) = village
        .after_days(&simulation.clock, 3)
        .and_then(|report| report.stocks.get(&selected).copied())
    {
        let _ = write!(
            result,
            " Stock après trois jours · {}. Réserve de quête · {}.",
            stock.remaining, stock.reserved
        );
    }
    Ok(result)
}

#[component]
pub(super) fn VillageControls(state: State, send: Callback<Edit>) -> impl IntoView {
    let form = Form::new();
    let result = RwSignal::new(String::new());
    let notice = draft::bind(
        "village.habitant",
        move || {
            let selected = form.selected.get();
            let doc = document(state);
            let record = doc.as_ref().and_then(GameplayDocument::village).map(|v| {
                serde_json::json!([
                    v.container,
                    v.resource,
                    v.seed,
                    id(&selected).ok().and_then(|key| v.residents.get(&key))
                ])
            });
            (selected, record.unwrap_or_default())
        },
        form.fields(),
        move || {
            form.load(document(state).as_ref());
            result.set(String::new());
        },
    );
    let submit = notice.submitter(send);
    let trial =
        move |direction| result.set(test_reaction(state, form, direction).unwrap_or_else(|e| e));
    let exists = move || {
        document(state).is_some_and(|d| {
            d.village().is_some_and(|v| {
                id(&form.selected.get()).is_ok_and(|key| v.residents.contains_key(&key))
            })
        })
    };
    view! {
        <Show when=move ||document(state).is_some_and(|doc|doc.surface_visible(CreatorSurface::Factions))>
        <details class="creator-village"><summary>"Habitants, souvenirs et métiers"</summary>
            <draft::DraftNotice notice=notice/>
            <label>"Habitant"<select prop:value=move ||form.selected.get()
                on:change=move |e|form.selected.set(event_target_value(&e))>
                <option value="">"Choisir un personnage amical"</option>
                {move ||people(state, None, false)}
            </select></label>
            <Show when=move ||!form.selected.get().is_empty()>
            <fieldset on:input=move |_|result.set(String::new())>
                <legend>"Règles communes du village"</legend>
                <label>"Coffre surveillé"<select prop:value=move ||form.chest.get() on:change=move |e|form.chest.set(event_target_value(&e))>
                    <option value="">"Choisir un coffre"</option>{move ||places(state, true)}
                </select></label>
                <label>"Ressource"<select prop:value=move ||form.resource.get() on:change=move |e|form.resource.set(event_target_value(&e))>
                    <option value="">"Choisir un objet"</option>{move ||places(state, false)}
                </select></label>
                {integer("Graine des événements", form.seed)}
            </fieldset>
            <fieldset on:input=move |_|result.set(String::new())>
                <legend>"Comportement de l’habitant"</legend>
                <label>"Objectif"<select prop:value=move ||form.goal.get() on:change=move |e|form.goal.set(event_target_value(&e))>
                    {[VillageGoal::Observe, VillageGoal::Guard, VillageGoal::Mediate].into_iter()
                        .map(|g|view!{<option value=goal_name(g)>{goal_name(g)}</option>}).collect_view()}
                </select></label>
                {policy("Retrait du coffre",form.taking)}{policy("Dépôt dans le coffre",form.returning)}
                {integer("Portée de vue (m)",form.range)}{integer("Durée du souvenir (min)",form.retention)}
                <label>"Source des rumeurs"<select prop:value=move ||form.informant.get()
                    on:change=move |e|form.informant.set(event_target_value(&e))>
                    <option value="">"Aucune"</option>{move ||people(state,id(&form.selected.get()).ok(),false)}
                </select></label>
                {integer("Délai de transmission (min)",form.delay)}
                <label>"Réplique protégée après un retrait observé"<input prop:value=move ||form.line.get()
                    on:input=move |e|form.line.set(event_target_value(&e)) maxlength="240"/></label>
                {work_fields(state, form)}
            </fieldset>
            <p>"Simuler une observation directe sans modifier la partie."</p>
            <button on:click=move |_|trial(TransferDirection::Take)>"Simuler un retrait"</button>
            <button on:click=move |_|trial(TransferDirection::Put)>"Simuler un dépôt"</button>
            <p role="status">{move ||result.get()}</p>
            <trial::Rehearsal state=state form=form/>
            <button on:click=move |_|submit.run(form.preview(state,false))>"Examiner la fiche"</button>
            <button disabled=move ||!exists() on:click=move |_|submit.run(form.preview(state,true))>"Examiner le retrait de la fiche"</button>
            </Show>
        </details>
        </Show>
    }
}
