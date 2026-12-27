//! Bind clips by catalogue identity and digest. Preview and history stay in the zone editor.
use super::{Edit, draft, edit};
use crate::asset_import_protocol::{ImportRequest, ImportResponse};
use forge_assets::governed_import::{GovernedAssetKind, GovernedImportAsset, RedistributionRights};
use forge_gameplay::{
    CreatorSurface, GameplayDocument, SoundBinding, SoundPin, SoundTarget, ZoneAudio,
    valid_sound_language,
};
use forge_project::authoring::AuthoringState;
use leptos::prelude::*;

type State = RwSignal<Option<AuthoringState>>;
type Text = RwSignal<String>;

fn document(state: State) -> Option<GameplayDocument> {
    state.get()?.zone_head?.corrections.gameplay.map(|doc| *doc)
}

#[derive(Clone)]
struct Choice {
    pin: SoundPin,
    name: String,
    rights: String,
}

fn pin_key(pin: SoundPin) -> String {
    format!("{}:{}", pin.asset_id, pin.sha256)
}

impl Choice {
    fn from_asset(asset: GovernedImportAsset) -> Option<Self> {
        let origin = asset.provenance;
        if asset.kind != GovernedAssetKind::Audio || !origin.rights.local_use {
            return None;
        }
        let status = match origin.rights.redistribution {
            RedistributionRights::Allowed => "Diffusion autorisée",
            RedistributionRights::Forbidden => "Usage local uniquement",
            RedistributionRights::Unknown => "Diffusion à confirmer",
        };
        Some(Self {
            pin: SoundPin {
                asset_id: asset.id,
                sha256: asset.payload.sha256,
            },
            name: asset.name,
            rights: format!("{status} · {} · {}", origin.author, origin.license),
        })
    }
}

#[derive(Clone, Copy)]
struct Collection {
    clips: RwSignal<Vec<Choice>>,
    loading: RwSignal<bool>,
    status: Text,
}
impl Collection {
    fn new() -> Self {
        Self {
            clips: RwSignal::new(Vec::new()),
            loading: RwSignal::new(false),
            status: RwSignal::new(String::new()),
        }
    }

    fn refresh(self) {
        if self.loading.get_untracked() {
            return;
        }
        self.loading.set(true);
        self.status.set("Lecture des sons…".into());
        wasm_bindgen_futures::spawn_local(async move {
            let response = crate::asset_import_ui::invoke(&ImportRequest::State).await;
            let _ = self.loading.try_set(false);
            let message = match response {
                Ok(ImportResponse::State { state }) => {
                    let clips = state
                        .catalog
                        .into_iter()
                        .flat_map(|c| c.assets)
                        .filter_map(Choice::from_asset)
                        .collect::<Vec<_>>();
                    let hint = if clips.is_empty() {
                        "Importer un son autorisé dans la collection pour le choisir ici."
                    } else {
                        ""
                    };
                    let _ = self.clips.try_set(clips);
                    hint.to_owned()
                }
                Ok(_) => "La collection n’a pas fourni la liste des sons.".into(),
                Err(error) => error,
            };
            let _ = self.status.try_set(message);
        });
    }

    fn selected(self, key: &str) -> Option<Choice> {
        self.clips
            .with(|rows| rows.iter().find(|row| pin_key(row.pin) == key).cloned())
    }

    fn options(self, selected: Text) -> impl IntoView {
        let key = selected.get();
        let stale = !key.is_empty() && self.selected(&key).is_none();
        let options = self
            .clips
            .get()
            .into_iter()
            .map(|row| view! { <option value=pin_key(row.pin)>{row.name}</option> })
            .collect_view();
        view! {
            {stale.then(||view!{<option value=key disabled=true>"Version à retrouver dans la collection"</option>})}
            {options}
        }
    }
}

fn target_options(doc: &GameplayDocument) -> Vec<(SoundTarget, String)> {
    let mut rows = Vec::new();
    if doc.surface_visible(CreatorSurface::Cinematics) {
        for sequence in doc.cinematics.iter().flat_map(|data| &data.sequences) {
            for (index, cue) in sequence.cues.iter().enumerate() {
                if let Some(text) = cue.text.as_deref().filter(|s| !s.trim().is_empty()) {
                    rows.push((
                        SoundTarget::Cue { cue: cue.id },
                        format!("{} · {} · {}", sequence.name, index + 1, excerpt(text)),
                    ));
                }
            }
        }
    }
    if doc.surface_visible(CreatorSurface::Dialogues) {
        for (index, dialogue) in doc.dialogues.iter().enumerate() {
            for (line, node) in dialogue
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| !n.text.trim().is_empty())
            {
                rows.push((
                    SoundTarget::Dialogue { node: node.id },
                    format!(
                        "Dialogue {} · {} · {}",
                        index + 1,
                        line + 1,
                        excerpt(&node.text)
                    ),
                ));
            }
        }
    }
    if doc.surface_visible(CreatorSurface::Places) {
        for place in &doc.places {
            rows.push((
                SoundTarget::Ambience { place: place.id },
                format!("Ambiance · {}", place.name),
            ));
            rows.push((
                SoundTarget::Music { place: place.id },
                format!("Musique · {}", place.name),
            ));
        }
    }
    if doc.surface_visible(CreatorSurface::Objects) {
        for object in &doc.objects {
            rows.push((
                SoundTarget::Effect { object: object.id },
                format!("Effet · {}", object.name),
            ));
        }
    }
    rows
}

fn excerpt(text: &str) -> String {
    let mut chars = text.chars();
    let mut excerpt: String = chars.by_ref().take(52).collect();
    if chars.next().is_some() {
        excerpt.push('…');
    }
    excerpt
}

#[derive(Clone, Copy)]
struct Form {
    selected: Text,
    language: Text,
    fallback: Text,
    clip: Text,
    subtitle: Text,
    gain: Text,
    range: Text,
    fade: Text,
}

impl Form {
    fn new() -> Self {
        let field = || RwSignal::new(String::new());
        Self {
            selected: field(),
            language: RwSignal::new("fr".into()),
            fallback: field(),
            clip: field(),
            subtitle: field(),
            gain: field(),
            range: field(),
            fade: field(),
        }
    }
    fn target(self) -> Option<SoundTarget> {
        serde_json::from_str(&self.selected.get()).ok()
    }
    fn voice(self) -> bool {
        self.target().is_some_and(SoundTarget::is_voice)
    }
    fn language(self) -> String {
        if self.voice() {
            self.language.get().trim().to_ascii_lowercase()
        } else {
            "und".into()
        }
    }

    fn exact(self, library: &ZoneAudio) -> Option<&SoundBinding> {
        let target = self.target()?;
        let tag = self.language();
        library
            .bindings
            .iter()
            .find(|b| b.target == target && b.language == tag)
    }

    fn load(self, state: State) {
        let doc = document(state);
        let library = doc.as_ref().and_then(|d| d.audio.as_ref());
        let entry = library.and_then(|lib| self.exact(lib));
        self.fallback.set(
            library
                .map_or("fr", |lib| lib.fallback_language.as_str())
                .to_owned(),
        );
        self.clip
            .set(entry.and_then(|e| e.clip).map(pin_key).unwrap_or_default());
        self.subtitle
            .set(entry.and_then(|e| e.subtitle.clone()).unwrap_or_default());
        self.gain
            .set(entry.map_or(80, |e| e.gain_percent).to_string());
        self.range
            .set(entry.map_or(15.0, |e| e.range_m).to_string());
        let fade = if self.target().is_some_and(SoundTarget::loops) {
            1000
        } else {
            0
        };
        self.fade.set(entry.map_or(fade, |e| e.fade_ms).to_string());
    }

    fn source(self, state: State) -> (String, serde_json::Value) {
        let key = format!("{}@{}", self.selected.get(), self.language());
        let record = document(state)
            .and_then(|d| d.audio)
            .map(|lib| serde_json::json!([lib.fallback_language, self.exact(&lib)]));
        (key, record.unwrap_or_default())
    }
    fn fields(self) -> Vec<draft::Field> {
        [
            self.clip,
            self.subtitle,
            self.gain,
            self.range,
            self.fade,
            self.fallback,
        ]
        .into_iter()
        .map(draft::Field::new)
        .collect()
    }

    fn binding(self, collection: Collection, target: SoundTarget) -> Result<SoundBinding, String> {
        let language = self.language();
        if target.is_voice() && (!valid_sound_language(&language) || language == "und") {
            return Err("Indiquer la langue de cette réplique, par exemple fr ou en.".into());
        }
        let gain_percent = self
            .gain
            .get()
            .parse()
            .ok()
            .filter(|v: &u8| *v <= 100)
            .ok_or("Choisir un volume de 0 à 100 %.")?;
        let range_m = self
            .range
            .get()
            .replace(',', ".")
            .parse()
            .ok()
            .filter(|v: &f32| (0.1..=1000.0).contains(v))
            .ok_or("Choisir une portée de 0,1 à 1 000 m.")?;
        let fade_ms = self
            .fade
            .get()
            .parse()
            .ok()
            .filter(|v: &u16| *v <= 15_000)
            .ok_or("Choisir un fondu de 0 à 15 000 ms.")?;
        let selected = self.clip.get();
        let clip = (!selected.is_empty())
            .then(|| {
                collection
                    .selected(&selected)
                    .map(|row| row.pin)
                    .ok_or("Actualiser la collection et choisir un son disponible.")
            })
            .transpose()?;
        let text = self.subtitle.get().trim().to_owned();
        let subtitle = (target.is_voice() && !text.is_empty()).then_some(text);
        if clip.is_none() && subtitle.is_none() {
            return Err(if target.is_voice() {
                "Choisir une voix ou saisir le sous-titre."
            } else {
                "Choisir un son dans la collection."
            }
            .into());
        }
        Ok(SoundBinding {
            target,
            language,
            clip,
            subtitle,
            gain_percent,
            range_m,
            fade_ms,
        })
    }

    fn preview(self, state: State, collection: Collection, remove: bool) -> Edit {
        untrack(|| {
            edit(state.get_untracked(), move |_, doc| {
                let target = self
                    .target()
                    .filter(|target| target_options(doc).iter().any(|(t, _)| t == target))
                    .ok_or("Choisir une réplique, un lieu ou un objet de la carte.")?;
                let mut library = doc.audio.clone().unwrap_or_else(|| ZoneAudio {
                    version: 1,
                    fallback_language: "fr".into(),
                    bindings: Vec::new(),
                });
                let language = self.language();
                let index = library
                    .bindings
                    .iter()
                    .position(|b| b.target == target && b.language == language);
                if remove {
                    library
                        .bindings
                        .remove(index.ok_or("Cette piste n’est plus associée à la carte.")?);
                } else {
                    if target.is_voice() {
                        library.fallback_language = self.fallback.get().trim().to_ascii_lowercase();
                        if !valid_sound_language(&library.fallback_language)
                            || library.fallback_language == "und"
                        {
                            return Err("Indiquer une langue de secours, par exemple fr.".into());
                        }
                    }
                    let binding = self.binding(collection, target)?;
                    if let Some(i) = index {
                        library.bindings[i] = binding
                    } else {
                        library.bindings.push(binding)
                    }
                }
                *doc=doc.with_audio((!library.bindings.is_empty()).then_some(library))
                .map_err(|_|"Vérifier la longueur du texte et la version du son pour ses autres usages.")?;
                Ok(())
            })
        })
    }
}

fn target_menu(state: State) -> impl IntoView {
    document(state)
        .map(|doc| target_options(&doc))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(target, label)| Some((serde_json::to_string(&target).ok()?, label)))
        .map(|(key, label)| view! {<option value=key>{label}</option>})
        .collect_view()
}

fn known_languages(form: Form, state: State) -> String {
    let labels = document(state)
        .and_then(|d| d.audio)
        .into_iter()
        .flat_map(|l| l.bindings)
        .filter(|b| Some(b.target) == form.target())
        .map(|b| b.language)
        .collect::<Vec<_>>();
    if labels.is_empty() {
        String::new()
    } else {
        format!("Langues enregistrées · {}", labels.join(", "))
    }
}

#[component]
pub(super) fn AudioControls(
    state: State,
    busy: RwSignal<bool>,
    send: Callback<Edit>,
) -> impl IntoView {
    let form = Form::new();
    let collection = Collection::new();
    let notice = draft::bind(
        "audio.piste",
        move || form.source(state),
        form.fields(),
        move || form.load(state),
    );
    let submit = notice.submitter(send);
    let exists = move || {
        document(state)
            .and_then(|d| d.audio)
            .is_some_and(|lib| form.exact(&lib).is_some())
    };
    let visible = move || document(state).is_some_and(|d| !target_options(&d).is_empty());
    let rights = move || {
        collection
            .selected(&form.clip.get())
            .map(|clip| clip.rights)
            .unwrap_or_default()
    };
    view! {
        <Show when=visible>
        <details class="creator-audio" on:toggle=move |_|{
            if collection.clips.get_untracked().is_empty() && collection.status.get_untracked().is_empty() {
                collection.refresh();
            }
        }>
            <summary>"Voix, ambiances et effets sonores"</summary>
            <draft::DraftNotice notice=notice/>
            <label>"Élément de la carte"
                <select prop:value=move ||form.selected.get() on:change=move |e|form.selected.set(event_target_value(&e))>
                    <option value="">"Choisir la source du son"</option>
                    {move ||target_menu(state)}
                </select>
            </label>
            <Show when=move ||form.target().is_some()>
                <Show when=move ||form.voice()>
                    <p>{move ||known_languages(form,state)}</p>
                    <label>"Langue de la réplique"
                        <input maxlength="24" placeholder="fr" prop:value=move ||form.language.get()
                            on:change=move |e|form.language.set(event_target_value(&e))/>
                    </label>
                    <label>"Sous-titre dans cette langue"
                        <textarea rows="2" placeholder="Conserver la réplique d’origine" prop:value=move ||form.subtitle.get()
                            on:input=move |e|form.subtitle.set(event_target_value(&e))></textarea>
                    </label>
                    <label>"Langue de secours de la carte"
                        <input maxlength="24" prop:value=move ||form.fallback.get()
                            on:input=move |e|form.fallback.set(event_target_value(&e))/>
                    </label>
                </Show>
                <label>"Son de la collection"
                    <select prop:value=move ||form.clip.get() on:change=move |e|form.clip.set(event_target_value(&e))>
                        <option value="">{move ||if form.voice() {"Texte seul"} else {"Choisir un son"}}</option>
                        {move ||collection.options(form.clip)}
                    </select>
                </label>
                <p>{rights}</p>
                <button disabled=move ||collection.loading.get() on:click=move |_|collection.refresh()>"Actualiser les sons"</button>
                <p role="status">{move ||collection.status.get()}</p>
                <Show when=move || !form.clip.get().is_empty()>
                    <label>"Volume (%)"<input type="number" min="0" max="100" step="1"
                        prop:value=move ||form.gain.get() on:input=move |e|form.gain.set(event_target_value(&e))/></label>
                    <Show when=move ||!form.voice()>
                        <label>"Portée (m)"<input type="number" min="0.1" max="1000" step="0.1"
                            prop:value=move ||form.range.get() on:input=move |e|form.range.set(event_target_value(&e))/></label>
                    </Show>
                    <label>"Durée du fondu (ms)"<input type="number" min="0" max="15000" step="1"
                        prop:value=move ||form.fade.get() on:input=move |e|form.fade.set(event_target_value(&e))/></label>
                </Show>
                <button disabled=move ||busy.get()||collection.loading.get()
                    on:click=move |_|submit.run(form.preview(state,collection,false))>"Examiner la piste"</button>
                <button disabled=move ||busy.get()||!exists()
                    on:click=move |_|submit.run(form.preview(state,collection,true))>"Examiner le retrait de la piste"</button>
            </Show>
        </details>
        </Show>
    }
}
