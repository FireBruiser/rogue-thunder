//! One GPU copy of the outgoing page preserves the exact selected print,
//! including its localized text, artwork, brush stroke and aspect ratio.
use super::*;
use crate::rewards::{Award, Perk};
use bevy::{
    asset::{RenderAssetUsages, uuid_handle},
    camera::Hdr,
    core_pipeline::{schedule::Core3d, upscaling::upscaling},
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{
            AsBindGroup, CachedPipelineState, CachedRenderPipelineId, Extent3d, PipelineCache,
            PipelineDescriptor, TextureDimension, TextureFormat,
        },
        renderer::{RenderContext, ViewQuery},
        sync_world::MainEntity,
        texture::GpuImage,
        view::ViewTarget,
    },
    shader::ShaderRef,
    ui::{ComputedUiRenderTargetInfo, ComputedUiTargetCamera, FocusPolicy},
    ui_render::render_pass::ui_pass,
};

const SHADER: Handle<Shader> = uuid_handle!("173f4411-cc54-42b7-a978-90e5f7201fcf");
const DURATION: f32 = 1.08;

#[derive(Component, PartialEq, Eq, Clone, Copy)]
pub(super) enum Print {
    Event(Perk),
    Promotion,
    Shop(usize),
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(super) struct TornPaper {
    // Center and size in normalized screen coordinates.
    #[uniform(0)]
    card: Vec4,
    #[uniform(1)]
    hangar: Vec4,
    #[uniform(2)]
    clock: Vec4,
    #[texture(3)]
    #[sampler(4)]
    page: Handle<Image>,
    #[texture(5)]
    #[sampler(6)]
    back: Handle<Image>,
}

impl UiMaterial for TornPaper {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

// Requests live for a single render. A back-side capture also restores the front.
#[derive(Resource, Default, Clone, ExtractResource)]
pub(crate) struct Capture {
    request: Option<(Entity, Handle<Image>)>,
    restore: Option<Handle<Image>>,
}

impl Capture {
    pub(super) fn requested(&self) -> bool {
        self.request.is_some()
    }

    pub(super) fn request(
        &mut self,
        images: &mut Assets<Image>,
        camera: Entity,
        size: UVec2,
        high_range: bool,
    ) -> Handle<Image> {
        let format = if high_range {
            TextureFormat::Rgba16Float
        } else {
            TextureFormat::Rgba8Unorm
        };
        let page = images.add(Image::new_uninit(
            Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            format,
            RenderAssetUsages::RENDER_WORLD,
        ));

        self.request = Some((camera, page.clone()));
        page
    }
}

impl TornPaper {
    pub(super) fn transition(page: Handle<Image>, clock: Vec4, focus: Vec2) -> Self {
        Self {
            page,
            back: Handle::default(),
            clock,
            card: Vec4::new(focus.x, focus.y, 1., 1.),
            hangar: Vec4::ONE,
        }
    }
    // The newly laid out UI fills the other side of the board. Restore the
    // front before presentation so the new page never flashes on screen.
    pub(super) fn capture_back(
        &mut self,
        capture: &mut Capture,
        images: &mut Assets<Image>,
        camera: Entity,
        size: UVec2,
        hdr: bool,
    ) {
        self.back = capture.request(images, camera, size, hdr);
        capture.restore = Some(self.page.clone());
    }

    pub(super) fn progress(&mut self, t: f32) {
        self.clock.x = t;
    }
}

#[derive(Component)]
pub(super) struct Flight {
    seed: u64,
    age: f32,
    phase: RunPhase,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Capture>()
        .add_plugins(UiMaterialPlugin::<TornPaper>::default());
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wgsl(include_str!("reward_tear.wgsl"), "reward_tear.wgsl"),
        )
        .expect("static reward shader");
    if app.get_sub_app(RenderApp).is_some() {
        app.add_plugins(ExtractResourcePlugin::<Capture>::default())
            .add_systems(Startup, warm_up);
        app.sub_app_mut(RenderApp)
            .add_systems(
                Render,
                finish_warm_up
                    .in_set(RenderSystems::PrepareResources)
                    .run_if(|r: Option<Res<Capture>>| r.is_some_and(|c| c.requested())),
            )
            .add_systems(Core3d, copy_page.after(ui_pass).before(upscaling));
    }
}

// Compile the pipeline in the ready room. Otherwise a cold first claim can
// briefly expose the next page while the GPU compiles the curl shader.
#[derive(Component)]
pub(super) struct Warmup;

fn warm_up(mut commands: Commands, mut papers: ResMut<Assets<TornPaper>>) {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: px(1.),
            height: px(1.),
            ..default()
        },
        FocusPolicy::Pass,
        Warmup,
        MaterialNode(papers.add(TornPaper {
            card: Vec4::ONE,
            hangar: Vec4::ONE,
            clock: Vec4::splat(-1.),
            page: Handle::default(),
            back: Handle::default(),
        })),
    ));
}

// The player can switch pages before async shader compilation completes.
// On the first capture, finish just the two UI pipelines used by the snapshot.
// Leave the rest of the 3D pipeline cache and all ordinary frames asynchronous.
fn finish_warm_up(mut pipelines: ResMut<PipelineCache>, mut ready: Local<bool>) {
    if *ready {
        return;
    }
    let ids: Vec<_> = pipelines
        .pipelines()
        .enumerate()
        .filter_map(|(i, p)| {
            let PipelineDescriptor::RenderPipelineDescriptor(desc) = &p.descriptor else {
                return None;
            };
            let shader = desc.fragment.as_ref()?.shader.id();
            (shader == SHADER.id() || shader == paint::SHADER.id())
                .then_some(CachedRenderPipelineId::new(i))
        })
        .collect();
    for id in &ids {
        pipelines.block_on_render_pipeline(*id);
    }
    *ready = ids.len() >= 2
        && ids.iter().all(|&id| {
            matches!(
                pipelines.get_render_pipeline_state(id),
                CachedPipelineState::Ok(_)
            )
        });
}

fn copy_page(
    view: ViewQuery<(&MainEntity, &ViewTarget)>,
    request: Option<Res<Capture>>,
    images: Res<RenderAssets<GpuImage>>,
    mut ctx: RenderContext,
) {
    let Some(request) = request else { return };
    let Some((camera, handle)) = request.request.as_ref() else {
        return;
    };
    let (id, target) = view.into_inner();
    if id.id() != *camera {
        return;
    }
    let Some(page) = images.get(handle.id()) else {
        return;
    };
    let src = target.main_texture();
    let dst = &page.texture;
    if src.format() == dst.format() && src.size() == dst.size() {
        ctx.command_encoder().copy_texture_to_texture(
            src.as_image_copy(),
            dst.as_image_copy(),
            src.size(),
        );
        if let Some(old) = request.restore.as_ref().and_then(|h| images.get(h.id()))
            && old.texture.format() == src.format()
            && old.texture.size() == src.size()
            && src
                .usage()
                .contains(bevy::render::render_resource::TextureUsages::COPY_DST)
        {
            ctx.command_encoder().copy_texture_to_texture(
                old.texture.as_image_copy(),
                src.as_image_copy(),
                src.size(),
            );
        }
    }
}

pub(crate) fn page_ready(capture: Option<Res<Capture>>) -> bool {
    capture.is_none_or(|capture| !capture.requested() || capture.restore.is_some())
}

fn confirmed(old: &RenderedStamp, run: &RoguelikeRun) -> Option<RewardChoice> {
    if run.pending_reward.is_some() || old.panel.is_some() {
        return None;
    }
    let choice = old.pending_reward?;
    let awarded = match choice {
        RewardChoice::ShopAircraft(i) => run.shop.plane_offers.get(i).is_some_and(|o| o.purchased),
        RewardChoice::ShopPilot(i) => run.shop.reward_offers.get(i).is_some_and(|o| o.purchased),
        RewardChoice::Salvage => run.phase == RunPhase::RouteMap && run.gold > old.gold,
        RewardChoice::Aircraft(_) | RewardChoice::Event(_) => {
            run.inventory.history.len() > old.acquisitions
        }
    };
    awarded.then_some(choice)
}

fn bounds(node: &ComputedNode, transform: &UiGlobalTransform, viewport: Vec2) -> Vec4 {
    let center = transform.translation / viewport;
    let size = node.size() * transform.to_scale_angle_translation().0 / viewport;
    Vec4::new(center.x, center.y, size.x, size.y)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time<Real>>,
    run: Res<RoguelikeRun>,
    old: Res<RenderedStamp>,
    overlay: Res<OverlayState>,
    mut capture: ResMut<Capture>,
    mut images: ResMut<Assets<Image>>,
    mut papers: ResMut<Assets<TornPaper>>,
    mut flights: Query<(Entity, &mut Flight, &MaterialNode<TornPaper>)>,
    controls: Query<(&UiAction, &ComputedNode, &UiGlobalTransform)>,
    prints: Query<(&Print, &ComputedNode, &UiGlobalTransform)>,
    root: Query<(&ComputedUiTargetCamera, &ComputedUiRenderTargetInfo), With<RoguelikeUiRoot>>,
    hdr: Query<(), With<Hdr>>,
    mut installation: Local<Option<usize>>,
    warm: Query<Entity, With<Warmup>>,
    mut audio: ResMut<AudioEventQueue>,
) {
    let showing = run.active
        && matches!(
            run.phase,
            RunPhase::RouteMap
                | RunPhase::BlackMarket
                | RunPhase::Briefing
                | RunPhase::PostCombatReward
        );
    let releasing = capture.requested();
    for (e, mut flight, material) in &mut flights {
        let prev = flight.age;
        if !releasing {
            flight.age += time.delta_secs().min(0.08);
        }
        if !showing
            || flight.age >= DURATION
            || run.seed != flight.seed
            || run.phase != flight.phase
            || overlay.panel.is_some()
            || overlay.confirm.is_some()
            || run.pending_reward.is_some()
        {
            commands.entity(e).despawn();
        } else if let Some(mut sheet) = papers.get_mut(&material.0) {
            sheet.clock.x = flight.age;
            if prev < 0.49 && flight.age >= 0.49 {
                audio.motion(Cue::Fly);
            }
            if prev < 0.90 && flight.age >= 0.90 {
                audio.motion(Cue::Stow);
            }
        }
    }
    if releasing {
        *capture = Capture::default();
        return;
    }
    let installed = installation.take();
    if !showing || old.seed != run.seed || !old.initialized {
        return;
    }

    // Installing a pod or mod returns from aircraft selection to the shop. Its
    // original illustration becomes available on that page on the next frame.
    if let Some(Panel::Fleet(FleetMode::Purchase(slot))) = old.panel
        && run.inventory.history.len() > old.acquisitions
        && run
            .shop
            .reward_offers
            .get(slot)
            .is_some_and(|o| o.purchased)
    {
        *installation = Some(slot);
        return;
    }
    let choice = confirmed(&old, &run);
    let print = if let Some(slot) = installed {
        Some(Print::Shop(slot))
    } else if old.has_miniboss_grant
        && run.pending_miniboss_grant.is_none()
        && run.phase == RunPhase::RouteMap
    {
        Some(Print::Promotion)
    } else if let Some(RewardChoice::Event(_)) = choice {
        run.inventory.history[old.acquisitions..]
            .iter()
            .find_map(|a| match a {
                Award::Perk { perk, .. } => Some(Print::Event(*perk)),
                _ => None,
            })
    } else {
        None
    };
    if choice.is_none() && print.is_none() {
        return;
    }

    let Ok((camera, target)) = root.single() else {
        return;
    };
    let Some(camera) = camera.get() else { return };
    let size = target.physical_size();
    if size.min_element() == 0 {
        return;
    }
    let viewport = size.as_vec2();
    let Some(hangar) = controls.iter().find_map(|(action, node, tf)| {
        matches!(
            action,
            UiAction::Panel(Panel::Fleet(FleetMode::Browse | FleetMode::Deploy))
        )
        .then(|| bounds(node, tf, viewport))
    }) else {
        return;
    };
    let card = prints.iter().find_map(|(id, node, tf)| (Some(*id) == print)
        .then(|| bounds(node, tf, viewport))).or_else(|| {
        controls.iter().find_map(|(action, node, tf)| {
            if matches!(action, UiAction::SelectReward(id) if Some(*id) == choice)
                || matches!(action, UiAction::ShopBuyReward(i) if choice == Some(RewardChoice::ShopPilot(*i))) {
                Some(bounds(node, tf, viewport))
            } else { None }
        })
    });
    let Some(card) = card.filter(|c| c.z > 0. && c.w > 0.) else {
        return;
    };

    audio.motion(Cue::Tear);
    let page = capture.request(&mut images, camera, size, hdr.contains(camera));
    // Keep the outgoing UI for just this render, without deferring game state.
    if let Ok(e) = warm.single() {
        commands.entity(e).despawn();
    }
    commands.spawn((
        poster::at(0., 0., 100., 100.),
        GlobalZIndex(24),
        FocusPolicy::Pass,
        MaterialNode(papers.add(TornPaper {
            card,
            hangar,
            page,
            back: Handle::default(),
            clock: Vec4::new(-1., 0., 0., 0.),
        })),
        Flight {
            age: 0.,
            seed: run.seed,
            phase: run.phase,
        },
    ));
}
