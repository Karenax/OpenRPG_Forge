//! Read-only Studio view, using the same UI systems as the module.
use super::*;
use bevy::time::TimeUpdateStrategy;
use bevy::{
    camera::RenderTarget,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
};
use forge_gameplay::GameplayDocument;
use std::time::Duration;

// The animation request uses the same scene, UI and 1920 × 1080 layout as
// the still. Only the readback is reduced for transport to the webview.
const MOTION_BAND: usize = 65535;
const FRAME_WIDTH: u32 = 800;
const FRAME_HEIGHT: u32 = 450;
const COLUMNS: u16 = 4;
const ROWS: u16 = 3;
const FRAME_COUNT: u16 = COLUMNS * ROWS;
const FRAME_BYTES: usize = FRAME_WIDTH as usize * FRAME_HEIGHT as usize * 4;

#[derive(Resource, Default)]
struct ResultFrame(Option<Vec<u8>>);

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    reason = "Bevy system parameters"
)]
fn populate(
    mut commands: Commands,
    panels: Query<Entity, With<Panel>>,
    areas: Query<Entity, With<ActionArea>>,
    mut hud: Query<(Entity, &mut Text), With<Hud>>,
    bars: Query<Entity, With<nautical::Gauge>>,
    runtime: Res<GameplayRuntime>,
    font: Res<UiFont>,
    ui: Res<NativeGameplayUi>,
    mut rows: Query<(&PanelChoice, &mut Node)>,
) {
    for (id, _) in &mut hud {
        commands.entity(id).insert(Visibility::Hidden);
    }
    let Some(view) = &ui.last_view else { return };
    let Some(sheet) = &view.sheet else { return };
    for panel in &panels {
        commands.entity(panel).insert(Visibility::Visible);
    }
    for area in &areas {
        render_actions(&mut commands, area, view, &font, 1.);
    }
    if matches!(sheet.page, Page::Dialogue | Page::Explore) {
        for (id, mut t) in &mut hud {
            t.0.clone_from(&sheet.hud);
            commands.entity(id).insert(Visibility::Visible);
        }
    }
    if sheet.page == Page::Explore
        && runtime
            .session()
            .document()
            .game_interface()
            .is_none_or(|f| f.show_vitals)
    {
        for id in &bars {
            commands.entity(id).insert(Visibility::Visible);
        }
    }
    for (choice, mut node) in &mut rows {
        if let PanelChoice::Command(cmd) = choice
            && !matches!(cmd, NativeGameplayCommand::Action(_))
        {
            node.display = if matches!(sheet.page, Page::Pause | Page::Saves)
                && matches!(
                    cmd,
                    NativeGameplayCommand::Save | NativeGameplayCommand::Quit
                ) {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy observer parameter")]
fn captured(event: On<ScreenshotCaptured>, mut frame: ResMut<ResultFrame>) {
    if let Ok(image) = event.image.clone().try_into_dynamic() {
        frame.0 = Some(image.into_rgba8().into_raw());
    }
}

#[allow(clippy::needless_pass_by_value, reason = "Bevy observer parameter")]
fn captured_motion(event: On<ScreenshotCaptured>, mut frame: ResMut<ResultFrame>) {
    if let Ok(image) = event.image.clone().try_into_dynamic() {
        frame.0 = Some(
            image
                .thumbnail_exact(FRAME_WIDTH, FRAME_HEIGHT)
                .into_rgba8()
                .into_raw(),
        );
    }
}

fn place_frame(atlas: &mut [u8], index: usize, pixels: &[u8]) -> Result<(), String> {
    let frames = usize::from(FRAME_COUNT);
    if index >= frames || pixels.len() != FRAME_BYTES || atlas.len() != frames * FRAME_BYTES {
        return Err("Dimensions de la séquence incorrectes.".into());
    }
    let stride = FRAME_WIDTH as usize * 4;
    let columns = usize::from(COLUMNS);
    let left = (index % columns) * stride;
    let top = (index / columns) * FRAME_HEIGHT as usize;
    for (row, line) in pixels.chunks_exact(stride).enumerate() {
        let start = (top + row) * stride * columns + left;
        atlas[start..start + stride].copy_from_slice(line);
    }
    Ok(())
}

// A freshly installed driver may still be compiling the UI pipelines
// when Bevy completes its first readback. Never publish a clear texture.
fn has_content(pixels: &[u8]) -> bool {
    let mut rgba = pixels.as_chunks::<4>().0.iter();
    rgba.next()
        .is_some_and(|first| rgba.any(|pixel| pixel != first && (first[3] != 0 || pixel[3] != 0)))
}

fn read_motion_frame(app: &mut App, target: &Handle<Image>) -> Result<Vec<u8>, String> {
    let mut request = true;
    // Keep poses fixed until the GPU readback completes. A later request
    // must not replace an earlier frame if the transfer takes several ticks.
    for _ in 0..96 {
        if request {
            app.world_mut()
                .spawn(Screenshot::image(target.clone()))
                .observe(captured_motion);
            request = false;
        }
        app.update();
        if let Some(pixels) = app.world_mut().resource_mut::<ResultFrame>().0.take() {
            if has_content(&pixels) {
                return Ok(pixels);
            }
            request = true;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    Err("Lecture de la séquence interrompue.".into())
}

fn render_motion(
    app: &mut App,
    target: &Handle<Image>,
    name: &str,
    portrait: bool,
) -> Result<Vec<u8>, String> {
    // Warm up the actual render target, including the scene and materials of
    // the animated leaf. Manual time prevents pipeline compilation or slow
    // screenshot delivery from consuming the turn before it can be sampled.
    for _ in 0..if portrait { 64 } else { 24 } {
        app.update();
        std::thread::sleep(Duration::from_millis(12));
    }
    let mut bytes =
        serde_json::to_vec(&(name, Vec::<()>::new())).map_err(|error| error.to_string())?;
    bytes.push(b'\n');
    let offset = bytes.len();
    bytes.resize(offset + FRAME_BYTES * usize::from(FRAME_COUNT), 0);
    let mut previous: Option<Vec<u8>> = None;
    let mut transitions = 0;
    for i in 0..FRAME_COUNT {
        if portrait {
            let world = app.world_mut();
            let mut query = world.query_filtered::<(&mut AvatarPreview, Has<nautical::PlayerPortrait>), With<ImageNode>>();
            let Ok((mut angle, in_sheet)) = query.single_mut(world) else {
                return Err("Le personnage 3D du module n’est pas chargé.".into());
            };
            angle.0 = (if in_sheet { 0.23 } else { 0. })
                + std::f32::consts::TAU * f32::from(i) / f32::from(FRAME_COUNT);
            // Publish the new camera pose before capturing the composite.
            app.update();
        } else if i != 0 {
            // Two substeps respect the gameplay animation's 60 ms delta cap.
            // Frame zero is the resting book. The other eleven intervals must
            // reach the end of the fade before the Studio pauses playback.
            let step =
                Duration::from_secs_f32(page_turn::SECONDS / f32::from(2 * (FRAME_COUNT - 1)));
            app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
            app.update();
            app.update();
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        }
        let pixels = read_motion_frame(app, target)?;
        place_frame(&mut bytes[offset..], usize::from(i), &pixels)?;
        if let Some(last) = &previous
            && pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(last.as_chunks::<4>().0)
                .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 12))
                .take(64)
                .count()
                == 64
        {
            transitions += 1;
        }
        previous = Some(pixels);
    }
    if transitions < FRAME_COUNT - 2 {
        return Err("L’animation demandée n’est pas visible sur cet écran.".into());
    }
    Ok(bytes)
}

/// Page of the shared navigation demonstrated by a non-custom preview screen.
fn page_for(screen: u8) -> Option<Page> {
    Some(match screen {
        1 => Page::Explore,
        2 => Page::Bag,
        3 => Page::Character,
        4 => Page::Techniques,
        5 => Page::Spellbook,
        6 => Page::Journal,
        7 => Page::Map,
        8 => Page::Dialogue,
        9 => Page::Merchant,
        10 => Page::Craft,
        11 => Page::Alchemy,
        12 => Page::Pause,
        13 => Page::Saves,
        24 => Page::Party,
        25 => Page::Orders,
        26 => Page::Relations,
        27 => Page::Combat,
        28 => Page::Loot,
        29 => Page::Storage,
        30 | 31 => Page::Trade,
        32 => Page::Camp,
        33 => Page::Rescue,
        34 => Page::Factions,
        _ => return None,
    })
}

fn interface_sheet(
    runtime: &GameplayRuntime,
    view: &GameView,
    screen: u8,
    motion: bool,
) -> Result<Sheet, String> {
    let mut nav = Navigation::default();
    nav.page = page_for(screen).ok_or("Écran inconnu")?;
    let mut sheet = nav.project(runtime.session(), view, true, None, true);
    sheet.screen = screen;
    sheet.design = runtime
        .session()
        .document()
        .game_interface()
        .and_then(|d| d.screen(screen))
        .cloned()
        .unwrap_or_default();
    if motion && matches!(screen, 5 | 6) && !sheet.design.show_art {
        return Err("Réactivez les illustrations du livre pour le feuilleter.".into());
    }
    Ok(sheet)
}

fn preview_assets(screen: u8) -> Option<String> {
    if matches!(screen, 2 | 3 | 16 | 17 | 19..=21) {
        std::env::var("FORGE_PREVIEW_ASSETS").ok()
    } else {
        None
    }
}

fn install_preview_time(app: &mut App, motion: bool, portrait: bool) {
    if !(motion || portrait) {
        return;
    }
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    if !portrait {
        app.add_systems(
            PostUpdate,
            page_turn::animate.before(bevy::ui::UiSystems::Layout),
        );
    }
}

fn adapter_name(app: &App) -> Result<String, String> {
    let adapter = app
        .sub_app(bevy::render::RenderApp)
        .world()
        .resource::<bevy::render::renderer::RenderAdapterInfo>();
    let name = adapter.name.clone();
    if let Ok(required) = std::env::var("WGPU_ADAPTER_NAME")
        && !name.to_lowercase().contains(&required.to_lowercase())
    {
        return Err("Carte graphique inattendue".into());
    }
    Ok(name)
}

fn capture_still(
    app: &mut App,
    target: &Handle<Image>,
    name: &str,
    portrait: bool,
) -> Result<Vec<u8>, String> {
    let mut request_at = if portrait { 64 } else { 24 };
    for i in 0..180 {
        if i == request_at {
            app.world_mut()
                .spawn(Screenshot::image(target.clone()))
                .observe(captured);
        }
        app.update();
        if let Some(pixels) = app.world_mut().resource_mut::<ResultFrame>().0.take() {
            if !has_content(&pixels) {
                request_at = i + 4;
                continue;
            }
            let nodes = layout_nodes(app.world_mut());
            let mut bytes = serde_json::to_vec(&(name, nodes)).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            bytes.extend(pixels);
            return Ok(bytes);
        }
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    Err("Le rendu de l’interface n’a pas abouti.".into())
}

fn layout_nodes(world: &mut World) -> Vec<(String, f32, f32, f32, f32)> {
    let mut nodes = Vec::new();
    for (part, node, transform, visible, image) in world
        .query::<(
            &nautical::chrome::LayoutPart,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&ImageNode>,
        )>()
        .iter(world)
    {
        let (scale, _, center) = transform.to_scale_angle_translation();
        let size = node.size() * scale.abs();
        if visible.get() && size.min_element() > 0.0 && image.is_none_or(|i| i.color != Color::NONE)
        {
            nodes.push((part.key.clone(), center.x, center.y, size.x, size.y));
        }
    }
    nodes
}

/// Runs once in the private module process, without opening a save or advancing gameplay.
pub fn render_interface_preview(
    doc: GameplayDocument,
    screen: u8,
    band: usize,
    options: impl FnOnce(&mut App),
) -> Result<Vec<u8>, String> {
    let overlay = matches!(screen, 14 | 16..=23).then_some(options);
    render_interface_preview_at(doc, screen, band, [1920, 1080], overlay)
}

/// Render directly at a project display size. The Studio's animation atlas
/// and its existing pipe still use the original 1080p reference layout.
pub fn render_interface_preview_at(
    doc: GameplayDocument,
    screen: u8,
    band: usize,
    [width, height]: [u32; 2],
    overlay: Option<impl FnOnce(&mut App)>,
) -> Result<Vec<u8>, String> {
    let motion = band == MOTION_BAND;
    if !matches!((width, height), (1920, 1080) | (2560, 1440) | (3840, 2160))
        || (motion && height != 1080)
    {
        return Err("Résolution d’aperçu indisponible.".into());
    }
    if motion && !matches!(screen, 2 | 3 | 5 | 6 | 16 | 17 | 19..=21) {
        return Err("Cet écran ne dispose pas d’une animation.".into());
    }
    let runtime = GameplayRuntime::new(
        doc,
        forge_core::ContentHash::from_bytes([0; 32]),
        None,
        false,
    )?;
    let custom = overlay.is_some();
    let mut view = game_view(runtime.session());
    if !custom {
        let sheet = interface_sheet(&runtime, &view, screen, motion)?;
        view.sheet = Some(sheet);
    }
    let assets = preview_assets(screen);
    let portrait = assets.is_some();
    if motion && matches!(screen, 2 | 3 | 16 | 17 | 19..=21) && !portrait {
        return Err("Aucun personnage 3D n’est disponible dans ce module.".into());
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(bevy::asset::AssetPlugin {
                file_path: assets.unwrap_or_else(|| "assets".to_owned()),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
    );
    let mut image = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((
        Camera2d,
        IsDefaultUiCamera,
        RenderTarget::Image(target.clone().into()),
        Msaa::Off,
    ));
    app.insert_resource(ClearColor(Color::NONE))
        .init_resource::<ResultFrame>()
        .insert_resource(runtime)
        .insert_resource(NativeGameplayUi {
            open: !custom,
            feedback: String::new(),
            last_view: (!custom).then_some(view),
            recovery: None,
        })
        .add_systems(Startup, spawn)
        .add_systems(PostStartup, populate)
        .add_systems(
            PostUpdate,
            (
                place_panel,
                nautical::pose,
                nautical::line_frames,
                nautical::style::free_layers,
                nautical::chrome::apply_layout,
                nautical::mask_frame_corners,
            )
                .chain()
                .before(bevy::ui::UiSystems::Layout),
        );
    install_preview_time(&mut app, motion, portrait);
    if portrait {
        install_party_portrait(&mut app);
    }
    if let Some(install) = overlay {
        install(&mut app);
    }
    app.finish();
    app.cleanup();
    let name = adapter_name(&app)?;
    if motion {
        return render_motion(&mut app, &target, &name, portrait);
    }
    capture_still(&mut app, &target, &name, portrait)
}

#[test]
fn readback_requires_visible_interface_content() {
    assert!(!has_content(&[]));
    assert!(!has_content(&[255; 16]));
    assert!(!has_content(&[0, 0, 0, 0, 255, 255, 255, 0]));
    assert!(has_content(&[0, 0, 0, 0, 255, 255, 255, 255]));
}
