//! A single instanced, alpha-blended draw into the printed world before Bevy UI.
//! Scene depth is read in the fragment shader so terrain can hide distant effects.
use super::{Ink, Stamp};
use crate::lithograph::{CombatInkPass, PrintPass, PrintSettings};
use bevy::{
    core_pipeline::{Core3dSystems, schedule::Core3d},
    mesh::VertexBufferLayout,
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{
                sampler, texture_2d, texture_depth_2d, texture_depth_2d_multisampled,
                uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        texture::GpuImage,
        view::{ViewDepthTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
    },
};

#[derive(Resource)]
struct Prints {
    atlas: Handle<Image>,
    shader: Handle<Shader>,
}

#[derive(Resource)]
struct Instances(RawBufferVec<Stamp>);

pub(super) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    let shader = app
        .world_mut()
        .resource_mut::<Assets<Shader>>()
        .add(Shader::from_wgsl(
            include_str!("ink_fx.wgsl"),
            "ink_fx.wgsl",
        ));
    let atlas =
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .add(crate::roguelike_ui::air_art::decode(include_bytes!(
                "../art/air-combat-fx.png"
            )));
    app.sub_app_mut(RenderApp)
        .insert_resource(Prints { atlas, shader })
        .insert_resource(Instances(RawBufferVec::new(BufferUsages::VERTEX)))
        .add_systems(RenderStartup, setup)
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, upload.in_set(RenderSystems::PrepareResources))
        .add_systems(
            Core3d,
            draw.after(PrintPass).in_set(CombatInkPass).in_set(Core3dSystems::PostProcess),
        );
}

fn extract(ink: Extract<Res<Ink>>, mut instances: ResMut<Instances>) {
    instances.0.clear();
    instances.0.extend(ink.batch.iter().copied());
}

fn upload(device: Res<RenderDevice>, queue: Res<RenderQueue>, mut instances: ResMut<Instances>) {
    if !instances.0.is_empty() {
        instances.0.write_buffer(&device, &queue);
    }
}

struct Variant {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

#[derive(Resource)]
struct Pipelines([Variant; 2]);

fn setup(mut commands: Commands, art: Res<Prints>, cache: Res<PipelineCache>) {
    let variants = [false, true].map(|msaa| {
        let layout = BindGroupLayoutDescriptor::new(
            "combat ink",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::VERTEX_FRAGMENT,
                (
                    uniform_buffer::<ViewUniform>(true),
                    if msaa {
                        texture_depth_2d_multisampled()
                    } else {
                        texture_depth_2d()
                    },
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        );
        let defs: Vec<bevy::shader::ShaderDefVal> = if msaa {
            vec!["MULTISAMPLED".into()]
        } else {
            vec![]
        };
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("combat ink".into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: art.shader.clone(),
                shader_defs: defs.clone(),
                buffers: vec![VertexBufferLayout {
                    array_stride: size_of::<Stamp>() as u64,
                    step_mode: VertexStepMode::Instance,
                    attributes: (0..3)
                        .map(|location| VertexAttribute {
                            format: VertexFormat::Float32x4,
                            offset: u64::from(location) * 16,
                            shader_location: location,
                        })
                        .collect(),
                }],
                ..default()
            },
            fragment: Some(FragmentState {
                shader: art.shader.clone(),
                shader_defs: defs,
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::COLOR,
                })],
                ..default()
            }),
            primitive: PrimitiveState {
                cull_mode: None,
                ..default()
            },
            ..default()
        });
        Variant { layout, id }
    });
    commands.insert_resource(Pipelines(variants));
}

fn draw(
    view: ViewQuery<(
        &ViewTarget,
        &ViewDepthTexture,
        &ViewUniformOffset,
        &PrintSettings,
    )>,
    art: Res<Prints>,
    images: Res<RenderAssets<GpuImage>>,
    instances: Res<Instances>,
    pipelines: Res<Pipelines>,
    cache: Res<PipelineCache>,
    views: Res<ViewUniforms>,
    mut ctx: RenderContext,
) {
    let (target, depth, offset, print) = view.into_inner();
    if !print.enabled()
        || instances.0.is_empty()
        || target.main_texture_format() != TextureFormat::Rgba16Float
    {
        return;
    }
    let variant = &pipelines.0[usize::from(depth.texture.sample_count() > 1)];
    let (Some(pipeline), Some(camera), Some(atlas), Some(buffer)) = (
        cache.get_render_pipeline(variant.id),
        views.uniforms.binding(),
        images.get(&art.atlas),
        instances.0.buffer(),
    ) else {
        return;
    };
    let group = ctx.render_device().create_bind_group(
        "combat ink",
        &cache.get_bind_group_layout(&variant.layout),
        &BindGroupEntries::sequential((camera, depth.view(), &atlas.texture_view, &atlas.sampler)),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("combat ink"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target.main_texture_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            ..default()
        });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[offset.offset]);
    pass.set_vertex_buffer(0, *buffer.slice(..));
    pass.draw(0..6, 0..instances.0.len() as u32);
}
