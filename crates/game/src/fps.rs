//! The frame rate, in the top right corner of the window.

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

/// Seconds between two updates of the label, so it stays readable.
const UPDATE_EVERY: f32 = 0.5;

/// The frame rate's text.
#[derive(Component)]
pub struct FpsText;

/// The label for a smoothed frame rate; a dash before there is one.
pub fn label(fps: Option<f64>) -> String {
    match fps {
        Some(fps) => format!("{fps:.0} fps"),
        None => "-- fps".into(),
    }
}

/// Adds the frame-rate indicator.
pub fn add(app: &mut App) {
    if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() {
        app.add_plugins(FrameTimeDiagnosticsPlugin::default());
    }
    app.add_systems(Startup, spawn).add_systems(Update, show);
}

fn spawn(mut commands: Commands) {
    commands.spawn((
        FpsText,
        Text::new(label(None)),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(Color::srgb(0.85, 0.85, 0.85)),
        TextShadow::default(),
        // Above the top bar and every menu.
        GlobalZIndex(i32::MAX),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(100.0),
            right: Val::Px(12.0),
            ..default()
        },
    ));
}

fn show(
    time: Res<Time>,
    diagnostics: Res<DiagnosticsStore>,
    mut since: Local<f32>,
    mut text: Single<&mut Text, With<FpsText>>,
) {
    *since += time.delta_secs();
    if *since < UPDATE_EVERY {
        return;
    }
    *since = 0.0;
    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed());
    let new = label(fps);
    if text.0 != new {
        text.0 = new;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;

    use super::{FpsText, add, label};

    #[test]
    fn the_label_rounds_to_whole_frames() {
        assert_eq!(label(None), "-- fps");
        assert_eq!(label(Some(59.6)), "60 fps");
        assert_eq!(label(Some(143.2)), "143 fps");
    }

    fn shown(app: &mut App) -> String {
        let mut q = app.world_mut().query_filtered::<&Text, With<FpsText>>();
        q.single(app.world()).expect("one indicator").0.clone()
    }

    #[test]
    fn the_indicator_shows_the_frame_rate_a_few_times_a_second() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                10,
            )));
        add(&mut app);
        app.update();
        assert_eq!(shown(&mut app), "-- fps", "nothing measured yet");
        for _ in 0..60 {
            app.update();
        }
        assert_eq!(shown(&mut app), "100 fps", "10 ms frames");
    }
}
