//! `settings.non_fullscreen_windows`: what happens to a window that can zoom but can't go full
//! screen, such as a browser's pop-up window or News.

use super::*;
use crate::WindowChrome::{self, Fullscreen, ZoomOnly};

const BROWSER: &str = "com.ardia.browser";
const NEWS: &str = "com.apple.news";

fn browser(id: u32) -> crate::PhysicalWindowId {
    crate::PhysicalWindowId {
        app: AppInstanceId {
            pid: 7,
            launched_at: 7,
        },
        window_id: id,
    }
}

fn news(id: u32) -> crate::PhysicalWindowId {
    crate::PhysicalWindowId {
        app: AppInstanceId {
            pid: 8,
            launched_at: 8,
        },
        window_id: id,
    }
}

/// A pop-up window's own frame.
fn popup() -> crate::Rect {
    crate::Rect {
        x: 300,
        y: 200,
        width: 500,
        height: 300,
    }
}

fn configured(setting: Option<&str>) -> Config {
    let settings = setting.map_or_else(String::new, |value| {
        format!("[settings]\nnon_fullscreen_windows = '{value}'\n")
    });
    Config::parse(&format!("version = 1\n{settings}")).unwrap()
}

fn runtime_for(setting: Option<&str>) -> WorkspaceRuntime<FakeBackend> {
    runtime_with_config(FakeBackend::default(), configured(setting))
}

/// Shows `windows` of `bundle_id` as the next observation, the first one focused.
fn observe(
    runtime: &mut WorkspaceRuntime<FakeBackend>,
    bundle_id: &str,
    windows: &[(crate::PhysicalWindowId, crate::Rect, WindowChrome)],
) {
    for (window, frame, _) in windows {
        runtime
            .backend
            .frames
            .entry(window.clone())
            .or_insert(*frame);
    }
    let frames: Vec<_> = windows
        .iter()
        .map(|(window, frame, _)| (window.clone(), *frame))
        .collect();
    let mut observation = observation_for_windows(bundle_id, &windows[0].0, &frames);
    let crate::AppObservation::Complete { windows: seen, .. } = &mut observation.applications[0]
    else {
        unreachable!()
    };
    for (seen, (_, _, chrome)) in seen.iter_mut().zip(windows) {
        seen.chrome = *chrome;
    }
    runtime.backend.observation = Some(observation);
}

fn cycle(runtime: &mut WorkspaceRuntime<FakeBackend>) {
    runtime.cycle(outputs(), &AtomicBool::new(false)).unwrap();
}

fn tiled(runtime: &WorkspaceRuntime<FakeBackend>, window: &crate::PhysicalWindowId) -> bool {
    runtime.workspaces.workspace_of(window).is_some()
}

fn floats(runtime: &WorkspaceRuntime<FakeBackend>, window: &crate::PhysicalWindowId) -> bool {
    runtime.workspaces.floating_workspace_of(window).is_some()
}

#[test]
fn by_default_a_window_that_cannot_go_full_screen_tiles() {
    let mut runtime = runtime_for(None);
    let (main, little) = (browser(1), browser(2));
    observe(
        &mut runtime,
        BROWSER,
        &[
            (little.clone(), popup(), ZoomOnly),
            (main.clone(), frame(0), Fullscreen),
        ],
    );
    cycle(&mut runtime);
    assert!(tiled(&runtime, &main));
    assert!(tiled(&runtime, &little));
}

#[test]
fn float_floats_every_zoom_only_window_at_its_own_size() {
    let mut runtime = runtime_for(Some("float"));
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(floats(&runtime, &window));
    assert_eq!(runtime.backend.frames[&window], popup(), "never stretched");

    // A window that can go full screen still tiles.
    let mut runtime = runtime_for(Some("float"));
    let main = browser(1);
    observe(
        &mut runtime,
        BROWSER,
        &[(main.clone(), frame(0), Fullscreen)],
    );
    cycle(&mut runtime);
    assert!(tiled(&runtime, &main));
}

#[test]
fn auto_floats_a_browsers_pop_up_window_and_tiles_news() {
    let mut runtime = runtime_for(Some("auto"));
    let (main, little) = (browser(1), browser(2));
    observe(
        &mut runtime,
        BROWSER,
        &[
            (little.clone(), popup(), ZoomOnly),
            (main.clone(), frame(0), Fullscreen),
        ],
    );
    cycle(&mut runtime);
    assert!(tiled(&runtime, &main));
    assert!(floats(&runtime, &little));
    assert_eq!(runtime.backend.frames[&little], popup());

    // News has no window that can go full screen, so its window is its main window.
    let mut runtime = runtime_for(Some("auto"));
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(tiled(&runtime, &window));
}

#[test]
fn auto_remembers_the_apps_main_window_after_it_closes() {
    let mut runtime = runtime_for(Some("auto"));
    let (main, first, second) = (browser(1), browser(2), browser(3));
    observe(
        &mut runtime,
        BROWSER,
        &[
            (first.clone(), popup(), ZoomOnly),
            (main.clone(), frame(0), Fullscreen),
        ],
    );
    cycle(&mut runtime);
    assert!(floats(&runtime, &first));

    // The main window closes (or parks on a hidden workspace, where it isn't observed): the
    // pop-up stays a float, and the next pop-up floats too.
    observe(&mut runtime, BROWSER, &[(first.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(floats(&runtime, &first));
    let elsewhere = crate::Rect { x: 100, ..popup() };
    observe(
        &mut runtime,
        BROWSER,
        &[
            (first.clone(), popup(), ZoomOnly),
            (second.clone(), elsewhere, ZoomOnly),
        ],
    );
    cycle(&mut runtime);
    assert!(floats(&runtime, &first));
    assert!(floats(&runtime, &second));
}

#[test]
fn a_rule_wins_over_the_setting() {
    let config = Config::parse(&format!(
        "version = 1\n[settings]\nnon_fullscreen_windows = 'float'\n\
         [[rules]]\nbundle_id = '{NEWS}'\naction = 'tile'"
    ))
    .unwrap();
    let mut runtime = runtime_with_config(FakeBackend::default(), config);
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(tiled(&runtime, &window));
}

#[test]
fn changing_the_setting_leaves_tiles_alone_and_takes_back_its_own_floats() {
    let mut runtime = runtime_for(None);
    let (main, little, next) = (browser(1), browser(2), browser(3));
    observe(
        &mut runtime,
        BROWSER,
        &[
            (little.clone(), popup(), ZoomOnly),
            (main.clone(), frame(0), Fullscreen),
        ],
    );
    cycle(&mut runtime);
    assert!(tiled(&runtime, &little));

    // Switched on: the tiled pop-up keeps its tile, and the next one floats.
    runtime.replace_config(configured(Some("auto")));
    observe(
        &mut runtime,
        BROWSER,
        &[
            (next.clone(), popup(), ZoomOnly),
            (little.clone(), popup(), ZoomOnly),
            (main.clone(), frame(0), Fullscreen),
        ],
    );
    cycle(&mut runtime);
    assert!(tiled(&runtime, &little));
    assert!(floats(&runtime, &next));

    // Switched off again: the float it made tiles, as when a float rule is removed.
    runtime.replace_config(configured(None));
    cycle(&mut runtime);
    assert!(tiled(&runtime, &next));
}

#[test]
fn a_float_the_setting_made_can_still_be_tiled_by_hand() {
    let mut runtime = runtime_for(Some("float"));
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(floats(&runtime, &window));

    runtime
        .toggle_float_window(window.clone(), outputs(), &AtomicBool::new(false))
        .unwrap();
    assert!(tiled(&runtime, &window));
    cycle(&mut runtime);
    assert!(tiled(&runtime, &window), "a tile stays a tile");
}

#[test]
fn auto_floats_the_pop_up_of_a_browser_routed_to_another_workspace() {
    let config = Config::parse(&format!(
        "version = 1\n[settings]\nnon_fullscreen_windows = 'auto'\n\
         [[rules]]\nbundle_id = '{BROWSER}'\naction = 'route'\nworkspace = 2"
    ))
    .unwrap();
    let mut runtime = runtime_with_config(FakeBackend::default(), config);
    let (main, little) = (browser(1), browser(2));
    observe(
        &mut runtime,
        BROWSER,
        &[(main.clone(), frame(0), Fullscreen)],
    );
    cycle(&mut runtime);
    assert_eq!(
        runtime.workspaces.workspace_of(&main),
        Some(WorkspaceId::TWO)
    );

    // The main window is parked with workspace 2, so only the pop-up is observed.
    observe(
        &mut runtime,
        BROWSER,
        &[(little.clone(), popup(), ZoomOnly)],
    );
    cycle(&mut runtime);
    assert!(floats(&runtime, &little));
    assert!(!tiled(&runtime, &little));
}

/// A new agent over `runtime`'s saved state, as after an update or a restart.
fn restart(
    runtime: WorkspaceRuntime<FakeBackend>,
    config: Config,
) -> WorkspaceRuntime<FakeBackend> {
    let state = runtime.workspaces.state();
    WorkspaceRuntime::with_backend_config_state(
        ManagementScope::Both,
        runtime.backend,
        runtime.parked.recovery_frames(),
        config,
        Some(state),
    )
}

#[test]
fn setting_back_to_tile_tiles_its_floats_after_a_restart() {
    let mut runtime = runtime_for(Some("float"));
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(floats(&runtime, &window));

    let mut runtime = restart(runtime, configured(Some("float")));
    cycle(&mut runtime);
    assert!(floats(&runtime, &window));

    runtime.replace_config(configured(None));
    cycle(&mut runtime);
    assert!(
        tiled(&runtime, &window),
        "a restart doesn't make it a float by hand"
    );
}

#[test]
fn a_hand_float_under_a_tile_rule_survives_a_restart() {
    let config = || {
        Config::parse(&format!(
            "version = 1\n[settings]\nnon_fullscreen_windows = 'float'\n\
             [[rules]]\nbundle_id = '{NEWS}'\naction = 'tile'"
        ))
        .unwrap()
    };
    let mut runtime = runtime_with_config(FakeBackend::default(), config());
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(tiled(&runtime, &window));
    runtime
        .toggle_float_window(window.clone(), outputs(), &AtomicBool::new(false))
        .unwrap();
    assert!(floats(&runtime, &window));

    let mut runtime = restart(runtime, config());
    cycle(&mut runtime);
    assert!(
        floats(&runtime, &window),
        "the tile rule keeps the setting out"
    );
}

#[test]
fn a_recalled_float_the_setting_would_make_tiles_again_on_tile() {
    use crate::window_memory::{RememberedWindow, WindowMemory};
    let mut runtime = runtime_for(Some("float"));
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    let mut remembered = WindowMemory::default();
    assert!(remembered.record(
        NEWS,
        vec![RememberedWindow {
            workspace: WorkspaceId::ONE,
            frame: popup(),
            floating: true,
            document: None,
            title: None,
        }],
        1,
    ));
    runtime.restore_window_memory(remembered);
    cycle(&mut runtime);
    assert!(floats(&runtime, &window));

    runtime.replace_config(configured(None));
    cycle(&mut runtime);
    assert!(
        tiled(&runtime, &window),
        "a recalled placement doesn't make it a float by hand"
    );
}

#[test]
fn a_fullscreen_false_rule_floats_only_its_apps_windows_that_cant_go_full_screen() {
    let config = Config::parse(&format!(
        "version = 1\n[[rules]]\nbundle_id = '{BROWSER}'\nfullscreen = false\naction = 'float'"
    ))
    .unwrap();
    let mut runtime = runtime_with_config(FakeBackend::default(), config);
    let (main, little) = (browser(1), browser(2));
    observe(
        &mut runtime,
        BROWSER,
        &[
            (little.clone(), popup(), ZoomOnly),
            (main.clone(), frame(0), Fullscreen),
        ],
    );
    cycle(&mut runtime);
    assert!(tiled(&runtime, &main));
    assert!(floats(&runtime, &little));

    // Another app's window that can't go full screen tiles, as the setting is still "tile".
    let window = news(1);
    observe(&mut runtime, NEWS, &[(window.clone(), popup(), ZoomOnly)]);
    cycle(&mut runtime);
    assert!(tiled(&runtime, &window));
}

#[test]
fn a_fullscreen_false_route_takes_every_pop_up_not_only_the_first_window() {
    let config = Config::parse(&format!(
        "version = 1\n[[rules]]\nbundle_id = '{BROWSER}'\nfullscreen = false\n\
         action = 'route'\nworkspace = 3"
    ))
    .unwrap();
    let mut runtime = runtime_with_config(FakeBackend::default(), config);
    let (main, little) = (browser(1), browser(2));
    observe(
        &mut runtime,
        BROWSER,
        &[(main.clone(), frame(0), Fullscreen)],
    );
    cycle(&mut runtime);
    assert_eq!(
        runtime.workspaces.workspace_of(&main),
        Some(WorkspaceId::ONE)
    );

    observe(
        &mut runtime,
        BROWSER,
        &[
            (little.clone(), popup(), ZoomOnly),
            (main.clone(), frame(0), Fullscreen),
        ],
    );
    cycle(&mut runtime);
    assert_eq!(
        runtime.workspaces.workspace_of(&little),
        Some(WorkspaceId::THREE)
    );
    assert_eq!(
        runtime.workspaces.workspace_of(&main),
        Some(WorkspaceId::ONE)
    );
}

#[test]
fn fullscreen_is_a_matcher_only_as_false() {
    assert!(Config::parse("version = 1\n[[rules]]\nfullscreen = false\naction = 'float'").is_ok());
    let error =
        Config::parse("version = 1\n[[rules]]\nfullscreen = true\naction = 'float'").unwrap_err();
    assert!(
        error.contains("fullscreen = true is not a matcher"),
        "{error}"
    );
}
