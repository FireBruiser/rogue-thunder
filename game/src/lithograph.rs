//! Print the chase camera's HDR colour and depth after AA, before the UI pass.
//! The menu artwork and the HUD are already printed, so never re-grade them.
use bevy::{
    anti_alias::contrast_adaptive_sharpening::cas,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{
                sampler, texture_2d, texture_depth_2d, texture_depth_2d_multisampled,
                uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, ViewQuery},
        texture::GpuImage,
        view::{ViewDepthTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
    },
};

use crate::{aircraft::Aircraft, wt_weather::WtWeatherState};

pub struct LithographPlugin;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PrintPass;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct CombatInkPass;

#[path = "time_stop.rs"]
mod time_stop;

#[derive(Component)]
pub(crate) struct SeaSurface;

#[derive(Component, Clone, Copy, Default, ExtractComponent, ShaderType)]
pub(crate) struct PrintSettings {
    // Horizontal wind displacement, sea level, effect enabled.
    world: Vec4,
    // Coverage, cloud base, layer thickness, sunlight.
    clouds: Vec4,
    // Mist inside a cloud, rain, snow, lightning.
    weather: Vec4,
    // Bounding spheres for nearby aircraft. Keep the ground in landscape
    // colours even when the camera is very close to the runway.
    aircraft: [Vec4; 8],
}

impl PrintSettings {
    pub(crate) fn enabled(&self) -> bool {
        self.world.w != 0.0
    }
}

#[derive(Resource)]
struct Artwork {
    shader: Handle<Shader>,
    bank: Handle<Image>,
}

impl Plugin for LithographPlugin {
    fn build(&self, app: &mut App) {
        time_stop::install(app);
        app.add_plugins((
            ExtractComponentPlugin::<PrintSettings>::default(),
            UniformComponentPlugin::<PrintSettings>::default(),
        ))
        .add_systems(Update, update_print.after(crate::camera::CameraSet));

        let shader = app
            .world_mut()
            .resource_mut::<Assets<Shader>>()
            .add(Shader::from_wgsl(
                include_str!("lithograph.wgsl"),
                "lithograph.wgsl",
            ));
        let bank = app.world_mut().resource_mut::<Assets<Image>>().add(
            crate::roguelike_ui::air_art::decode(include_bytes!("../art/cloud-bank.png")),
        );
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(Artwork { shader, bank })
                .add_systems(RenderStartup, prepare_pipelines)
                .add_systems(
                    Core3d,
                    print_pass.after(cas).in_set(PrintPass).in_set(Core3dSystems::PostProcess),
                );
        }
    }
}

fn update_print(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    weather: Res<WtWeatherState>,
    run: Res<crate::roguelike::RoguelikeRun>,
    cut: Option<Res<crate::roguelike_ui::BattleCut>>,
    sea: Query<&Transform, With<SeaSurface>>,
    aircraft: Query<(&Transform, &Aircraft)>,
    mut cameras: Query<(&Transform, &mut PrintSettings)>,
    mut bypass: Local<bool>,
    mut displacement: Local<Vec2>,
) {
    if keys.just_pressed(KeyCode::F6) {
        *bypass = !*bypass;
    }
    *displacement += weather.wind_vel.xz() * time.delta_secs();
    let sea_level = sea.single().map_or(-1.0e6, |t| t.translation.y);
    let p = &weather.profile;
    let leaving_battle = cut.is_some_and(|c| c.pullback.is_some());
    for (camera, mut print) in &mut cameras {
        print.world = displacement
            .extend(sea_level)
            .extend(if *bypass || (!leaving_battle && (run.is_hangar_camera() || run.is_briefing_camera())) {
                0.0
            } else {
                1.0
            });
        print.clouds = Vec4::new(
            p.layer0_coverage,
            p.layer0_start_m,
            p.layer0_thickness_m,
            p.sun_scale,
        );
        print.weather = Vec4::new(
            weather.in_cloud_density,
            p.rain_intensity,
            p.snow_intensity,
            weather.lightning_flash,
        );
        print.aircraft.fill(Vec4::ZERO);
        let close = aircraft
            .iter()
            .filter(|(tf, _)| tf.translation.distance_squared(camera.translation) < 600.0 * 600.0);
        for (slot, (tf, plane)) in print.aircraft.iter_mut().zip(close) {
            *slot = tf.translation.extend(plane.spec.wing_span.max(9.0) * 0.72);
        }
    }
}

struct PrintPipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

#[derive(Resource)]
struct Pipelines {
    single: PrintPipeline,
    multisampled: PrintPipeline,
}

fn prepare_pipelines(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    fullscreen: Res<FullscreenShader>,
    artwork: Res<Artwork>,
) {
    // F8 switches between temporal / post AA and 4x MSAA at runtime.
    let prepare = |msaa| {
        let layout = BindGroupLayoutDescriptor::new(
            "lithograph",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    if msaa {
                        texture_depth_2d_multisampled()
                    } else {
                        texture_depth_2d()
                    },
                    uniform_buffer::<ViewUniform>(true),
                    uniform_buffer::<PrintSettings>(true),
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        );
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("lithograph".into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: artwork.shader.clone(),
                shader_defs: if msaa {
                    vec!["MULTISAMPLED".into()]
                } else {
                    vec![]
                },
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        });
        PrintPipeline { layout, id }
    };
    commands.insert_resource(Pipelines {
        single: prepare(false),
        multisampled: prepare(true),
    });
}

fn print_pass(
    view: ViewQuery<(
        &ViewTarget,
        &ViewDepthTexture,
        &ViewUniformOffset,
        &PrintSettings,
        &DynamicUniformIndex<PrintSettings>,
    )>,
    pipelines: Res<Pipelines>,
    cache: Res<PipelineCache>,
    views: Res<ViewUniforms>,
    prints: Res<ComponentUniforms<PrintSettings>>,
    images: Res<RenderAssets<GpuImage>>,
    artwork: Res<Artwork>,
    mut ctx: RenderContext,
) {
    let (target, depth, offset, settings, index) = view.into_inner();
    if !settings.enabled() || target.main_texture_format() != TextureFormat::Rgba16Float {
        return;
    }
    let variant = if depth.texture.sample_count() > 1 {
        &pipelines.multisampled
    } else {
        &pipelines.single
    };
    let (Some(pipeline), Some(camera), Some(data), Some(bank)) = (
        cache.get_render_pipeline(variant.id),
        views.uniforms.binding(),
        prints.uniforms().binding(),
        images.get(&artwork.bank),
    ) else {
        return;
    };

    // Only swap after all resources are ready. Until then keep the original frame.
    let pass = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "lithograph",
        &cache.get_bind_group_layout(&variant.layout),
        &BindGroupEntries::sequential((
            pass.source,
            depth.view(),
            camera,
            data,
            &bank.texture_view,
            &bank.sampler,
        )),
    );
    let mut rp = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("lithograph"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: pass.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    rp.set_pipeline(pipeline);
    rp.set_bind_group(0, &group, &[offset.offset, index.index()]);
    rp.draw(0..3, 0..1);
}
