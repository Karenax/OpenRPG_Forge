fn camera_controls(
    screen: RwSignal<u8>,
    current: impl Fn() -> CanvasPart + Copy + Send + Sync + 'static,
    value: impl Fn() -> forge_gameplay::ScreenPart + Copy + Send + Sync + 'static,
    change: impl Fn(forge_gameplay::ScreenPart) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let portrait =
        move || matches!(screen.get(), 2 | 3 | 16 | 17 | 19..=21) && current().id == "avatar";
    view! {
        <Show when=portrait>
        <div class="part-appearance" role="group" aria-label="Portrait 3D">
            <strong>"Portrait 3D"</strong>
            <div class="part-pair">
                <label>"Angle de vue (°)"
                    <input type="number" min="-180" max="180" step="1"
                        prop:value=move || value().yaw.to_string()
                        on:change=move |e| {
                            let mut p = value();
                            if let Ok(v) = event_target_value(&e).parse::<i32>() {
                                p.yaw = v.clamp(-180, 180) as i16;
                                change(p);
                            }
                        }/>
                </label>
                <label>"Inclinaison (°)"
                    <input type="number" min="-40" max="40" step="1"
                        prop:value=move || value().pitch.to_string()
                        on:change=move |e| {
                            let mut p = value();
                            if let Ok(v) = event_target_value(&e).parse::<i32>() {
                                p.pitch = v.clamp(-40, 40) as i16;
                                change(p);
                            }
                        }/>
                </label>
            </div>
            <div class="part-pair">
                <label>"Zoom (%)"
                    <input type="number" min="50" max="200" step="1"
                        prop:value=move || value().zoom.to_string()
                        on:change=move |e| {
                            let mut p = value();
                            if let Ok(v) = event_target_value(&e).parse::<i32>() {
                                p.zoom = v.clamp(50, 200) as u16;
                                change(p);
                            }
                        }/>
                </label>
                <label>"Éclairage (%)"
                    <input type="number" min="20" max="200" step="1"
                        prop:value=move || value().light.to_string()
                        on:change=move |e| {
                            let mut p = value();
                            if let Ok(v) = event_target_value(&e).parse::<i32>() {
                                p.light = v.clamp(20, 200) as u16;
                                change(p);
                            }
                        }/>
                </label>
            </div>
                <label>"Rotation automatique (°/s)"
                    <input type="number" min="-90" max="90" step="1"
                        prop:value=move || value().spin.to_string()
                        on:change=move |e| {
                            let mut p = value();
                            if let Ok(v) = event_target_value(&e).parse::<i32>() {
                                p.spin = v.clamp(-90, 90) as i16;
                                change(p);
                            }
                        }/>
                </label>
            <small>"0 arrête la rotation. Une valeur négative inverse le sens."</small>
        </div>
        </Show>
    }
}
