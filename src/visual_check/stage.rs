use crate::{
    add_features,
    house::{HouseFile, paintable::Paintable},
    installations::isolation::RunRow,
    land::LandFolder,
    renderer,
    sky::{clock::Clock, playback::Playback},
    ui::{link::Link, popover::Trigger},
    visual_check::{PROJECT_FOLDER, log, output_folder, picture::Picture},
};
use bevy::{
    app::PluginsState,
    asset::{AssetMetaCheck, UntypedAssetId, VisitAssetDependencies},
    camera::{ImageRenderTarget, NormalizedRenderTarget, RenderTarget},
    ecs::{
        message::{MessageCursor, MessageMutator},
        system::RunSystemOnce,
    },
    input::{
        ButtonState,
        gestures::PinchGesture,
        keyboard::{Key, KeyboardInput, NativeKey},
        mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel},
        touch::TouchPhase,
    },
    log::LogPlugin,
    picking::{
        PickingSystems,
        hover::HoverMap,
        mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings},
        pointer::PointerInput,
    },
    prelude::*,
    render::{
        RenderApp, RenderPlugin,
        render_asset::RenderAssets,
        render_resource::{CachedPipelineState, PipelineCache, PollType, TextureFormat},
        renderer::RenderDevice,
        texture::GpuImage,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    shader::ShaderCacheError,
    tasks::tick_global_task_pools_on_main_thread,
    time::TimeUpdateStrategy,
    ui::{CalculatedClip, Checked, IsDefaultUiCamera, UiGlobalTransform},
    ui_widgets::{Button, Slider},
    window::{
        CursorEntered, CursorIcon, CursorLeft, CursorMoved, PrimaryWindow, RequestRedraw,
        SystemCursorIcon, WindowEvent, WindowResolution,
    },
    winit::WinitPlugin,
};
use std::{
    collections::BTreeSet,
    env, fs, iter,
    path::Path,
    thread,
    time::{Duration, Instant},
};

// why: a house has dozens of circuits, and all their rows work alike
const RUN_ROW: &str = "Circuit or pipes";
pub(super) const SIZE: UVec2 = UVec2::new(1280, 800);
const FRAME: Duration = Duration::from_micros(16_667);
// why: a card gets its size one frame after its text and its scroll bar one later, so the third has nothing new
const QUIET_FRAMES: u8 = 3;
// why: the first run after a build once took over 12 seconds to get its shaders
const LONGEST_WAIT: Duration = Duration::from_secs(45);
const LONGEST_READBACK_FRAMES: usize = 20;
// why: 21 June 2026 at 16:00 in Latvia, because the app itself starts in the current year
const START_MINUTES_SINCE_1970: u64 = 1_782_046_800 / 60;
const PART_SEARCH_STEP_PIXELS: usize = 8;
const PART_EDGE_PIXELS: f32 = 4.0;
const SCROLL_PIXELS: f32 = 60.0;
const LONGEST_SCROLL_STEPS: usize = 30;
const OUTSIDE_WINDOW: Vec2 = Vec2::new(-20.0, 400.0);

#[derive(Clone, Copy)]
pub(super) struct Opening {
    pub(super) house: &'static str,
    pub(super) land: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Control {
    pub(super) entity: Entity,
    pub(super) name: String,
    pub(super) area: Rect,
    pub(super) is_checked: bool,
    is_reachable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Grip {
    Left,
    ShiftAndLeft,
    Middle,
    Right,
    ShiftAndRight,
}

pub(super) const GRIPS: [Grip; 5] = [
    Grip::Left,
    Grip::ShiftAndLeft,
    Grip::Middle,
    Grip::Right,
    Grip::ShiftAndRight,
];

impl Grip {
    fn button(self) -> MouseButton {
        match self {
            Self::Left | Self::ShiftAndLeft => MouseButton::Left,
            Self::Middle => MouseButton::Middle,
            Self::Right | Self::ShiftAndRight => MouseButton::Right,
        }
    }

    fn holds_shift(self) -> bool {
        matches!(self, Self::ShiftAndLeft | Self::ShiftAndRight)
    }
}

#[derive(Resource, Clone)]
struct Canvas(ImageRenderTarget);

#[derive(Resource, Default)]
struct Frames(Vec<(usize, Image)>);

pub(super) struct Stage {
    pub(super) app: App,
    redraws: MessageCursor<RequestRedraw>,
    // why: the window forgets the cursor outside it, but a drag goes on there
    cursor: Vec2,
    pub(super) seen_controls: BTreeSet<String>,
    pub(super) clicked_controls: BTreeSet<String>,
}

fn draw_on_canvas(camera: On<Add<Camera3d>>, canvas: Res<Canvas>, mut commands: Commands) {
    commands
        .entity(camera.entity)
        .insert((RenderTarget::Image(canvas.0.clone()), IsDefaultUiCamera));
}

// why: Bevy sends mouse input to the window, where nothing is drawn during the check
fn point_at_canvas(canvas: Res<Canvas>, mut inputs: MessageMutator<PointerInput>) {
    for input in inputs.read() {
        input.location.target = NormalizedRenderTarget::Image(canvas.0.clone());
    }
}

fn copy_folder(from: &Path, to: &Path) -> Result {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

// why: clicks repaint houses and move them on their lands, which must not change the user's files
fn enter_copy_of_files() -> Result {
    let project = Path::new(PROJECT_FOLDER);
    let copy = output_folder()
        .join("files")
        .join(std::process::id().to_string());
    env::set_current_dir(project)?;
    if copy.exists() {
        fs::remove_dir_all(&copy)?;
    }
    for folder in ["houses", "lands"] {
        copy_folder(&project.join(folder), &copy.join(folder))?;
    }
    env::set_current_dir(copy)?;
    Ok(())
}

fn new_app(opening: Opening) -> Result<App> {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: WindowResolution::new(SIZE.x, SIZE.y)
                        .with_scale_factor_override(1.0),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: format!("{PROJECT_FOLDER}/assets"),
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..renderer::plugin()
            })
            .disable::<LogPlugin>()
            // why: without an event loop there is no window, so the check runs on a locked screen too
            .disable::<WinitPlugin>(),
    );
    // why: as in a real window on macOS, and the app adds mipmaps to every image in Rgba8UnormSrgb
    let canvas = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Bgra8UnormSrgb, None);
    let canvas = app.world_mut().resource_mut::<Assets<Image>>().add(canvas);
    app.insert_resource(Canvas(canvas.into()))
        .init_resource::<Frames>()
        .add_observer(draw_on_canvas)
        .add_systems(First, point_at_canvas.in_set(PickingSystems::PostInput));
    add_features(&mut app);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
        .insert_resource(Clock::from_utc(START_MINUTES_SINCE_1970)?)
        .insert_resource(HouseFile(opening.house.into()))
        .insert_resource(LandFolder(opening.land.map(Into::into)));
    while app.plugins_state() == PluginsState::Adding {
        tick_global_task_pools_on_main_thread();
        thread::yield_now();
    }
    app.finish();
    app.cleanup();
    Ok(app)
}

impl Stage {
    pub(super) fn open(opening: Opening) -> Result<Self> {
        enter_copy_of_files()?;
        let mut stage = Self {
            app: new_app(opening)?,
            redraws: MessageCursor::default(),
            cursor: Vec2::ZERO,
            seen_controls: BTreeSet::new(),
            clicked_controls: BTreeSet::new(),
        };
        stage.settle()?;
        Ok(stage)
    }

    pub(super) fn get<R: Resource>(&self) -> Result<&R> {
        let missing = || format!("{} is missing", std::any::type_name::<R>());
        Ok(self.app.world().get_resource().ok_or_else(missing)?)
    }

    pub(super) fn update(&mut self) -> Result {
        self.app.update();
        self.app
            .world()
            .resource::<RenderDevice>()
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })?;
        Ok(())
    }

    fn render_world(&self) -> &World {
        self.app.sub_app(RenderApp).world()
    }

    fn image_ids(&mut self) -> Vec<UntypedAssetId> {
        let world = self.app.world_mut();
        let mut ids = Vec::new();
        for (_, material) in world.resource::<Assets<StandardMaterial>>().iter() {
            material.visit_dependencies(&mut |id| ids.push(id));
        }
        let mut nodes = world.query::<&ImageNode>();
        ids.extend(nodes.iter(world).map(|node| node.image.id().untyped()));
        ids
    }

    fn is_loading(&mut self) -> bool {
        let images = self.image_ids();
        let world = self.app.world_mut();
        let mut models = world.query::<&WorldAssetRoot>();
        let assets = world.resource::<AssetServer>();
        images
            .into_iter()
            .any(|id| assets.load_state(id).is_loading())
            || models.iter(world).any(|model| {
                assets
                    .recursive_dependency_load_state(&model.0)
                    .is_loading()
            })
    }

    fn is_compiling_shaders(&self) -> bool {
        self.render_world()
            .resource::<PipelineCache>()
            .waiting_pipelines()
            .next()
            .is_some()
    }

    fn has_requested_redraw(&mut self) -> bool {
        let world = self.app.world();
        let messages = world.resource::<Messages<RequestRedraw>>();
        let has_request = self.redraws.read(messages).count() > 0;
        // why: a running clock asks for frames until somebody stops it
        has_request && *world.resource::<Playback>() == Playback::Paused
    }

    fn activity(&mut self) -> Option<&'static str> {
        if self.has_requested_redraw() {
            Some("still asks for new frames")
        } else if self.is_loading() {
            Some("still loads textures or models")
        } else if self.is_compiling_shaders() {
            Some("still compiles shaders")
        } else {
            None
        }
    }

    pub(super) fn settle(&mut self) -> Result {
        let start = Instant::now();
        let mut quiet_frames = 0;
        while quiet_frames < QUIET_FRAMES {
            self.update()?;
            // why: a broken app would only log the same error until the time is up
            if log::has_errors() {
                return Err(self.problems().join("; ").into());
            }
            let activity = self.activity();
            if let Some(activity) = activity
                && start.elapsed() > LONGEST_WAIT
            {
                return Err(format!("the app never came to rest, as it {activity}").into());
            }
            quiet_frames = if activity.is_none() {
                quiet_frames + 1
            } else {
                0
            };
        }
        let names = self.controls().into_iter().map(|control| control.name);
        self.seen_controls.extend(names);
        Ok(())
    }

    pub(super) fn count<C: Component>(&mut self) -> usize {
        let world = self.app.world_mut();
        world.query_filtered::<(), With<C>>().iter(world).count()
    }

    pub(super) fn problems(&mut self) -> Vec<String> {
        let mut problems = log::take_errors();
        let used: BTreeSet<_> = self.image_ids().into_iter().collect();
        let images = self.render_world().resource::<RenderAssets<GpuImage>>();
        for id in used {
            if id.try_typed().is_ok_and(|id| images.get(id).is_none()) {
                let assets = self.app.world().resource::<AssetServer>();
                let name = assets
                    .get_path(id)
                    .map_or_else(|| id.to_string(), |path| path.to_string());
                problems.push(format!("image {name} is used but was never loaded"));
            }
        }
        for pipeline in self.render_world().resource::<PipelineCache>().pipelines() {
            // why: a shader still on its way is not a problem, and would hide the real one
            if let CachedPipelineState::Err(error) = &pipeline.state
                && !matches!(
                    error,
                    ShaderCacheError::ShaderNotLoaded(_)
                        | ShaderCacheError::ShaderImportNotYetAvailable
                )
            {
                problems.push(format!("shader error: {error}"));
            }
        }
        problems
    }

    pub(super) fn film(
        &mut self,
        frame_count: usize,
        mut before_frame: impl FnMut(&mut Self) -> Result,
    ) -> Result<Vec<Picture>> {
        let canvas = self.get::<Canvas>()?.0.handle.clone();
        for number in 0..frame_count {
            before_frame(self)?;
            self.app
                .world_mut()
                .spawn(Screenshot::image(canvas.clone()))
                .observe(
                    move |mut shot: On<ScreenshotCaptured>, mut frames: ResMut<Frames>| {
                        frames.0.push((number, std::mem::take(&mut shot.image)));
                    },
                );
            self.update()?;
        }
        for _ in 0..LONGEST_READBACK_FRAMES {
            if self.get::<Frames>()?.0.len() == frame_count {
                break;
            }
            self.update()?;
        }
        let mut frames = std::mem::take(&mut self.app.world_mut().resource_mut::<Frames>().0);
        if frames.len() != frame_count {
            return Err(format!("only {} of {frame_count} frames arrived", frames.len()).into());
        }
        frames.sort_by_key(|(number, _)| *number);
        frames
            .into_iter()
            .map(|(_, image)| Picture::try_from(image))
            .collect()
    }

    pub(super) fn hide_interface(&mut self) {
        let world = self.app.world_mut();
        let mut roots = world.query_filtered::<&mut Visibility, (With<Node>, Without<ChildOf>)>();
        for mut visibility in roots.iter_mut(world) {
            *visibility = Visibility::Hidden;
        }
    }

    pub(super) fn picture(&mut self) -> Result<Picture> {
        let frames = self.film(1, |_| Ok(()))?;
        Ok(frames.into_iter().next().ok_or("no frame arrived")?)
    }

    // why: Bevy's window backend writes every input twice, on its own and as a window event
    fn send<M: Message + Clone + Into<WindowEvent>>(&mut self, input: M) {
        let world = self.app.world_mut();
        world.write_message(input.clone());
        world.write_message::<WindowEvent>(input.into());
    }

    fn window(&mut self) -> Result<(Entity, Mut<'_, Window>)> {
        let world = self.app.world_mut();
        let mut windows = world.query_filtered::<(Entity, &mut Window), With<PrimaryWindow>>();
        Ok(windows.single_mut(world)?)
    }

    // why: as in winit on macOS, which goes on telling the place outside the window while a button is held
    fn send_move(&mut self, position: Vec2) -> Result {
        let screen = Rect::from_corners(Vec2::ZERO, SIZE.as_vec2());
        let (window, mut shown) = self.window()?;
        let was_inside = shown.cursor_position().is_some();
        let is_inside = screen.contains(position);
        if was_inside && !is_inside {
            shown.set_cursor_position(None);
            self.send(CursorLeft { window });
        } else if is_inside && !was_inside {
            self.send(CursorEntered { window });
        }
        self.send_place(position)?;
        let delta = position - self.cursor;
        self.cursor = position;
        self.send(MouseMotion { delta });
        Ok(())
    }

    fn send_place(&mut self, position: Vec2) -> Result {
        let (window, mut shown) = self.window()?;
        let delta = shown.cursor_position().map(|before| position - before);
        shown.set_cursor_position(Some(position));
        self.send(CursorMoved {
            window,
            position,
            delta,
        });
        Ok(())
    }

    pub(super) fn zoom_in(&mut self, lines: f32) -> Result {
        self.scroll(lines)?;
        self.settle()
    }

    pub(super) fn scroll(&mut self, lines: f32) -> Result {
        let (window, _) = self.window()?;
        self.send(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: lines,
            window,
            phase: TouchPhase::Moved,
        });
        Ok(())
    }

    // why: one step of a drag, whose button the caller holds while it films
    pub(super) fn drag_by(&mut self, pixels: Vec2) -> Result {
        self.send_move(self.cursor + pixels)
    }

    fn send_key(&mut self, key_code: KeyCode, state: ButtonState) -> Result {
        let (window, _) = self.window()?;
        self.send(KeyboardInput {
            key_code,
            // why: the app reads only the place of a key, not its letter
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
        self.update()
    }

    pub(super) fn press_key(&mut self, key_code: KeyCode) -> Result {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            self.send_key(key_code, state)?;
        }
        self.settle()
    }

    pub(super) fn press_key_with(&mut self, held: KeyCode, key_code: KeyCode) -> Result {
        self.send_key(held, ButtonState::Pressed)?;
        self.press_key(key_code)?;
        self.send_key(held, ButtonState::Released)
    }

    pub(super) fn pinch(&mut self, magnification: f32) -> Result {
        self.send_place(self.cursor)?;
        self.send(PinchGesture(magnification));
        self.settle()
    }

    pub(super) fn press(&mut self, button: MouseButton, state: ButtonState) -> Result {
        let (window, shown) = self.window()?;
        // why: winit tells the place again with a button, but on macOS not when it goes up outside the window
        if shown.cursor_position().is_some() {
            self.send_place(self.cursor)?;
        }
        self.send(MouseButtonInput {
            button,
            state,
            window,
        });
        self.update()
    }

    pub(super) fn move_to(&mut self, position: Vec2) -> Result {
        self.send_move(position)?;
        self.settle()
    }

    // why: a part under the mouse shows its name, which would count as a change of the picture
    pub(super) fn leave_window(&mut self) -> Result {
        self.move_to(OUTSIDE_WINDOW)
    }

    pub(super) fn cursor_icon(&mut self) -> Result<SystemCursorIcon> {
        let world = self.app.world_mut();
        let mut icons = world.query_filtered::<&CursorIcon, With<PrimaryWindow>>();
        let icon = icons.single(world)?.as_system().copied();
        Ok(icon.ok_or("the cursor is a picture")?)
    }

    pub(super) fn click_at(&mut self, position: Vec2) -> Result {
        self.send_move(position)?;
        self.update()?;
        self.click_in_place()
    }

    fn click_in_place(&mut self) -> Result {
        self.press(MouseButton::Left, ButtonState::Pressed)?;
        self.press(MouseButton::Left, ButtonState::Released)
    }

    pub(super) fn double_click_at(&mut self, position: Vec2) -> Result {
        self.click_at(position)?;
        self.click_at(position)?;
        self.settle()
    }

    pub(super) fn drag(&mut self, grip: Grip, from: Vec2, to: Vec2) -> Result {
        const STEPS: u8 = 8;
        let button = grip.button();
        self.send_move(from)?;
        self.update()?;
        if grip.holds_shift() {
            self.send_key(KeyCode::ShiftLeft, ButtonState::Pressed)?;
        }
        self.press(button, ButtonState::Pressed)?;
        for _ in 0..STEPS {
            self.drag_by((to - from) / f32::from(STEPS))?;
            self.update()?;
        }
        self.press(button, ButtonState::Released)?;
        if grip.holds_shift() {
            self.send_key(KeyCode::ShiftLeft, ButtonState::Released)?;
        }
        self.settle()
    }

    pub(super) fn texts_in(&self, entity: Entity) -> Vec<String> {
        let world = self.app.world();
        let is_hidden = |entity: Entity| {
            world
                .get::<Node>(entity)
                .is_some_and(|node| node.display == Display::None)
        };
        let mut texts = Vec::new();
        let mut waiting = vec![entity];
        while let Some(entity) = waiting.pop() {
            // why: a hidden tooltip repeats the name of its button
            if is_hidden(entity) {
                continue;
            }
            if let Some(text) = world.get::<Text>(entity) {
                texts.push(text.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                waiting.extend(children.iter().rev());
            }
        }
        texts
    }

    pub(super) fn is_shown(&mut self, text: &str) -> bool {
        let world = self.app.world_mut();
        let mut texts = world.query::<(&Text, &ComputedNode, &InheritedVisibility)>();
        texts.iter(world).any(|(shown, node, visibility)| {
            shown.0 == text && visibility.get() && node.size() != Vec2::ZERO
        })
    }

    pub(super) fn shown_text_count(&mut self) -> usize {
        let world = self.app.world_mut();
        let mut texts = world.query_filtered::<(&ComputedNode, &InheritedVisibility), With<Text>>();
        texts
            .iter(world)
            .filter(|(node, visibility)| visibility.get() && node.size() != Vec2::ZERO)
            .count()
    }

    pub(super) fn texts_outside_their<C: Component>(&mut self) -> Vec<String> {
        const ROUNDING_PIXELS: f32 = 1.0;
        let world = self.app.world_mut();
        let mut rows =
            world.query_filtered::<(Entity, &ComputedNode, &UiGlobalTransform), With<C>>();
        let rows: Vec<_> = rows
            .iter(world)
            .map(|(row, node, place)| (row, area_of(node, place).inflate(ROUNDING_PIXELS)))
            .collect();
        let texts = world.query::<(Entity, &Text, &ComputedNode, &UiGlobalTransform)>();
        let parents = |entity| {
            iter::successors(Some(entity), |&entity| {
                world.get::<ChildOf>(entity).map(ChildOf::parent)
            })
        };
        let mut outside = Vec::new();
        for (entity, text, node, place) in texts.iter_manual(world) {
            let text_area = area_of(node, place);
            let row = (rows.iter()).find(|(row, _)| parents(entity).any(|parent| parent == *row));
            if row.is_some_and(|(_, row)| row.union(text_area) != *row) {
                outside.push(text.0.clone());
            }
        }
        outside
    }

    // why: a layer has a row of text and a thin strip, and only the row is easy to point at
    pub(super) fn places_of_rows<C: Component>(&mut self) -> Vec<Vec2> {
        const SHORTEST_ROW_PIXELS: f32 = 200.0;
        let world = self.app.world_mut();
        let mut rows = world.query_filtered::<(&ComputedNode, &UiGlobalTransform), With<C>>();
        rows.iter(world)
            .filter(|(node, _)| node.size().x > SHORTEST_ROW_PIXELS)
            .map(|(_, transform)| transform.translation)
            .collect()
    }

    fn name_of(&self, control: Entity) -> String {
        let world = self.app.world();
        if world.get::<Link>(control).is_some() {
            return "Link".into();
        }
        if world.get::<RunRow>(control).is_some() {
            return RUN_ROW.into();
        }
        let texts = self.texts_in(control);
        let first = texts.first().map(String::as_str).unwrap_or_default();
        // why: these two buttons show what is open now, so their text is no lasting name
        if world.get::<Trigger>(control).is_some() {
            if texts.get(1).is_some_and(|text| text.starts_with("on ")) {
                return "House and land".into();
            }
            if first.contains(':') {
                return "Time and date".into();
            }
        }
        let name = world
            .get::<AccessibleLabel>(control)
            .map_or(first, |label| label.0.as_str());
        // why: the total price follows the comma
        name.split(',').next().unwrap_or_default().into()
    }

    pub(super) fn controls(&mut self) -> Vec<Control> {
        let world = self.app.world_mut();
        let mut query = world.query_filtered::<(
            Entity,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&CalculatedClip>,
            Has<Checked>,
        ), Or<(With<Button>, With<Slider>)>>();
        let screen = Rect::from_corners(Vec2::ZERO, SIZE.as_vec2());
        let found: Vec<_> = query
            .iter(world)
            .filter(|(_, node, _, visibility, ..)| visibility.get() && node.size() != Vec2::ZERO)
            .map(|(entity, node, transform, _, clip, is_checked)| {
                let middle = transform.translation;
                let is_reachable =
                    screen.contains(middle) && clip.is_none_or(|clip| clip.contains_point(middle));
                let area = Rect::from_center_size(middle, node.size());
                (entity, area, is_checked, is_reachable)
            })
            .collect();
        found
            .into_iter()
            .map(|(entity, area, is_checked, is_reachable)| Control {
                entity,
                name: self.name_of(entity),
                area,
                is_checked,
                is_reachable,
            })
            .collect()
    }

    // why: a checked row is stored in another place, and would otherwise change its number
    pub(super) fn run_rows(&mut self) -> Vec<Control> {
        let mut rows = self.controls();
        rows.retain(|control| control.name == RUN_ROW);
        rows.sort_by(|a, b| a.area.min.y.total_cmp(&b.area.min.y));
        rows
    }

    pub(super) fn control(&mut self, name: &str) -> Result<Control> {
        let mut controls = self.controls();
        let shown: BTreeSet<_> = controls
            .iter()
            .map(|control| control.name.clone())
            .collect();
        controls.retain(|control| control.name == name);
        match controls.as_slice() {
            [control] => Ok(control.clone()),
            [] => Err(format!("no control {name:?} among {shown:?}").into()),
            _ => Err(format!("more than one control is called {name:?}").into()),
        }
    }

    fn is_hovering(&self, entity: Entity) -> bool {
        let world = self.app.world();
        let hovered = world.resource::<HoverMap>().values();
        hovered.flat_map(|hits| hits.keys()).any(|&hit| {
            iter::successors(Some(hit), |&entity| {
                world.get::<ChildOf>(entity).map(ChildOf::parent)
            })
            .any(|ancestor| ancestor == entity)
        })
    }

    pub(super) fn reach(&mut self, control: &Control) -> Result<Control> {
        let is_same = |other: &Control| other.entity == control.entity;
        let gone = || format!("{:?} went away", control.name);
        for _ in 0..LONGEST_SCROLL_STEPS {
            let current = self.controls().into_iter().find(is_same).ok_or_else(gone)?;
            if current.is_reachable {
                return Ok(current);
            }
            let middle = SIZE.as_vec2() / 2.0;
            let step = if current.area.center().y > middle.y {
                -SCROLL_PIXELS
            } else {
                SCROLL_PIXELS
            };
            self.send_move(middle.with_x(current.area.center().x))?;
            let (window, _) = self.window()?;
            self.send(MouseWheel {
                unit: MouseScrollUnit::Pixel,
                x: 0.0,
                y: step,
                window,
                phase: TouchPhase::Moved,
            });
            self.settle()?;
        }
        Err(format!("{:?} cannot be scrolled into view", control.name).into())
    }

    pub(super) fn point_at(&mut self, control: &Control) -> Result<Control> {
        let control = self.reach(control)?;
        self.move_to(control.area.center())?;
        if self.is_hovering(control.entity) {
            Ok(control)
        } else {
            Err(format!(
                "something covers {:?}, or it cannot be picked",
                control.name
            )
            .into())
        }
    }

    pub(super) fn click_control(&mut self, control: &Control) -> Result {
        let control = self.point_at(control)?;
        self.click_in_place()?;
        self.clicked_controls.insert(control.name);
        Ok(())
    }

    pub(super) fn click(&mut self, name: &str) -> Result {
        let control = self.control(name)?;
        self.click_control(&control)?;
        self.settle()
    }

    pub(super) fn click_slider(&mut self, name: &str, share: f32) -> Result {
        let control = self.control(name)?;
        self.point_at(&control)?;
        let area = control.area;
        self.click_at(Vec2::new(
            area.min.x.lerp(area.max.x, share),
            area.center().y,
        ))?;
        self.clicked_controls.insert(control.name);
        self.settle()
    }

    // why: only finds places to click, while the click itself goes through the mouse
    pub(super) fn places_of<C: Component>(&mut self) -> Result<Vec<(Entity, Vec2)>> {
        self.app
            .world_mut()
            .run_system_once(find_places::<C>)
            .map_err(|error| error.to_string().into())
    }

    pub(super) fn parts_in_view(&mut self) -> Result<Vec<(Paintable, Vec2)>> {
        let mut parts = Vec::<(Paintable, Vec2)>::new();
        for (entity, place) in self.places_of::<Paintable>()? {
            if let Some(&part) = self.app.world().get::<Paintable>(entity)
                && parts.iter().all(|(other, _)| *other != part)
            {
                parts.push((part, place));
            }
        }
        Ok(parts)
    }
}

fn area_of(node: &ComputedNode, place: &UiGlobalTransform) -> Rect {
    Rect::from_center_size(place.translation, node.size())
}

fn find_places<C: Component>(
    camera: Single<(&Camera, &GlobalTransform)>,
    mut ray_cast: MeshRayCast,
    wanted: Query<(), With<C>>,
    parents: Query<&ChildOf>,
    // why: the name beside the mouse covers a place without catching the mouse there
    nodes: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility), Without<Pickable>>,
) -> Vec<(Entity, Vec2)> {
    let (camera, transform) = *camera;
    let mut entity_at = |place: Vec2| {
        let ray = camera.viewport_to_world(transform, place).ok()?;
        let (hit, _) = ray_cast
            .cast_ray(ray, &MeshRayCastSettings::default())
            .first()?;
        iter::once(*hit)
            .chain(parents.iter_ancestors(*hit))
            .find(|entity| wanted.contains(*entity))
    };
    let is_covered = |place: Vec2| {
        nodes.iter().any(|(node, transform, visibility)| {
            visibility.get() && node.contains_point(*transform, place)
        })
    };
    let mut found = Vec::<(Entity, Vec2)>::new();
    for y in (0..SIZE.y).step_by(PART_SEARCH_STEP_PIXELS) {
        for x in (0..SIZE.x).step_by(PART_SEARCH_STEP_PIXELS) {
            let place = UVec2::new(x, y).as_vec2();
            let Some(entity) = entity_at(place).filter(|_| !is_covered(place)) else {
                continue;
            };
            if found.iter().any(|(other, _)| *other == entity) {
                continue;
            }
            let is_inside = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                .into_iter()
                .all(|side| entity_at(place + side * PART_EDGE_PIXELS) == Some(entity));
            if is_inside {
                found.push((entity, place));
            }
        }
    }
    found
}
