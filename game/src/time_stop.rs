//! Final world-only colour pass for time stop. Reuse the player's actual mesh
//! buffers and scene depth to put back only visible aircraft pixels. This also
//! works when the chase camera orbits or another aircraft passes in front.
use super::{CombatInkPass, PrintPass, PrintSettings};
use crate::{
    aircraft::PlayerControlled,
    rewards::Perk,
    roguelike::{RoguelikeRun, RunPhase},
};
use bevy::{
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    mesh::{MeshVertexBufferLayoutRef, VertexBufferLayout},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        mesh::{RenderMesh, RenderMeshBufferInfo, allocator::MeshAllocator},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{
                texture_2d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::{ViewDepthTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
    },
};
use std::collections::HashMap;

#[derive(Resource)]
struct Frame {
    // Player position and remaining seconds, taken from the gameplay clock.
    stop: UniformBuffer<Vec4>,
    warmed: bool,
    meshes: Vec<AssetId<Mesh>>,
    transforms: RawBufferVec<[[f32; 4]; 4]>,
}

#[derive(Resource)]
struct ShaderSource(Handle<Shader>);

pub(super) fn install(app: &mut App) {
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    let shader = app
        .world_mut()
        .resource_mut::<Assets<Shader>>()
        .add(Shader::from_wgsl(
            include_str!("time_stop.wgsl"),
            "time_stop.wgsl",
        ));
    app.sub_app_mut(RenderApp)
        .insert_resource(ShaderSource(shader))
        .insert_resource(Frame {
            stop: UniformBuffer::default(),
            warmed: false,
            meshes: Vec::new(),
            transforms: RawBufferVec::new(BufferUsages::VERTEX),
        })
        .add_systems(RenderStartup, setup)
        .add_systems(ExtractSchedule, extract)
        .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
        .add_systems(
            Core3d,
            draw.after(PrintPass)
                .after(CombatInkPass)
                .in_set(Core3dSystems::PostProcess),
        );
}

fn extract(
    run: Extract<Res<RoguelikeRun>>,
    player: Extract<Query<(Entity, &GlobalTransform), With<PlayerControlled>>>,
    children: Extract<Query<&Children>>,
    parts: Extract<Query<(&Mesh3d, &GlobalTransform, &InheritedVisibility)>>,
    mut frame: ResMut<Frame>,
) {
    frame.meshes.clear();
    frame.transforms.clear();
    let active = run.time_stopped();
    if run.phase != RunPhase::InCombat {
        frame.warmed = false;
        return;
    }
    // Compile the aircraft layouts before the first press of X. Do not
    // traverse the hierarchy again until the ability is actually running.
    if !active
        && (frame.warmed || run.inventory.stop_used || run.inventory.pilot != Some(Perk::Star))
    {
        return;
    }
    let Ok((entity, root)) = player.single() else {
        return;
    };
    frame
        .stop
        .set(root.translation().extend(run.inventory.stop));
    for child in children.iter_descendants(entity) {
        if let Ok((mesh, transform, visible)) = parts.get(child)
            && visible.get()
        {
            frame.meshes.push(mesh.id());
            if active {
                frame
                    .transforms
                    .push(transform.to_matrix().to_cols_array_2d());
            }
        }
    }
}

fn prepare(
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut frame: ResMut<Frame>,
    mut pipelines: ResMut<Pipelines>,
    meshes: Res<RenderAssets<RenderMesh>>,
    cache: Res<PipelineCache>,
) {
    if frame.meshes.is_empty() {
        return;
    }
    // The procedural and imported aircraft have different vertex layouts.
    // Bind just POSITION at its original stride without copying any geometry.
    let mut loaded = true;
    for id in &frame.meshes {
        let Some(mesh) = meshes.get(*id) else {
            loaded = false;
            continue;
        };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            continue;
        }
        for variant in &mut pipelines.0 {
            if let std::collections::hash_map::Entry::Vacant(slot) =
                variant.layouts.entry(mesh.layout.clone())
            {
                let Ok(position) = mesh
                    .layout
                    .0
                    .get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(4)])
                else {
                    continue;
                };
                let mut desc = variant.aircraft.clone();
                desc.vertex.buffers.push(position);
                slot.insert(cache.queue_render_pipeline(desc));
            }
        }
    }
    frame.warmed = loaded;
    if !frame.transforms.is_empty() {
        frame.stop.write_buffer(&device, &queue);
        frame.transforms.write_buffer(&device, &queue);
    }
}

struct Variant {
    layout: BindGroupLayoutDescriptor,
    world: CachedRenderPipelineId,
    aircraft: RenderPipelineDescriptor,
    layouts: HashMap<MeshVertexBufferLayoutRef, CachedRenderPipelineId>,
}

#[derive(Resource)]
struct Pipelines([Variant; 2]);

fn setup(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    fullscreen: Res<FullscreenShader>,
    shader: Res<ShaderSource>,
) {
    let variants = [false, true].map(|msaa| {
        let layout = BindGroupLayoutDescriptor::new(
            "time stop",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::VERTEX_FRAGMENT,
                (
                    uniform_buffer::<ViewUniform>(true),
                    uniform_buffer::<Vec4>(false),
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    if msaa {
                        texture_depth_2d_multisampled()
                    } else {
                        texture_depth_2d()
                    },
                ),
            ),
        );
        let defs: Vec<bevy::shader::ShaderDefVal> = if msaa {
            vec!["MULTISAMPLED".into()]
        } else {
            vec![]
        };
        let fragment = |entry: &'static str| {
            Some(FragmentState {
                shader: shader.0.clone(),
                entry_point: Some(entry.into()),
                shader_defs: defs.clone(),
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            })
        };
        let world = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("time stop: blue print".into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: fragment("blue_print"),
            ..default()
        });
        let aircraft = RenderPipelineDescriptor {
            label: Some("time stop: keep airframe".into()),
            layout: vec![layout.clone()],
            vertex: VertexState {
                shader: shader.0.clone(),
                entry_point: Some("airframe_vertex".into()),
                shader_defs: defs.clone(),
                buffers: vec![VertexBufferLayout::from_vertex_formats(
                    VertexStepMode::Instance,
                    [VertexFormat::Float32x4; 4],
                )],
                ..default()
            },
            fragment: fragment("restore"),
            primitive: PrimitiveState {
                cull_mode: None,
                ..default()
            },
            ..default()
        };
        Variant {
            layout,
            world,
            aircraft,
            layouts: HashMap::new(),
        }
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
    frame: Res<Frame>,
    variants: Res<Pipelines>,
    cache: Res<PipelineCache>,
    views: Res<ViewUniforms>,
    meshes: Res<RenderAssets<RenderMesh>>,
    allocator: Res<MeshAllocator>,
    mut ctx: RenderContext,
) {
    if frame.transforms.is_empty() {
        return;
    }
    let (target, depth, offset, _) = view.into_inner();
    if target.main_texture_format() != TextureFormat::Rgba16Float {
        return;
    }
    let msaa = depth.texture.sample_count() > 1;
    let v = &variants.0[usize::from(msaa)];
    let (Some(world), Some(camera), Some(stop), Some(transforms)) = (
        cache.get_render_pipeline(v.world),
        views.uniforms.binding(),
        frame.stop.binding(),
        frame.transforms.buffer(),
    ) else {
        return;
    };

    // Do not tint the entire airframe while waiting for a new mesh layout.
    if v.layouts.is_empty()
        || v.layouts
            .values()
            .any(|id| cache.get_render_pipeline(*id).is_none())
    {
        return;
    }
    let write = target.post_process_write();
    let group = ctx.render_device().create_bind_group(
        "time stop",
        &cache.get_bind_group_layout(&v.layout),
        &BindGroupEntries::sequential((camera, stop, write.source, depth.view())),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("time stop"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: write.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            ..default()
        });
    pass.set_pipeline(world);
    pass.set_bind_group(0, &group, &[offset.offset]);
    pass.draw(0..3, 0..1);
    pass.set_vertex_buffer(0, *transforms.slice(..));
    for (i, id) in frame.meshes.iter().enumerate() {
        let (Some(mesh), Some(vertices)) = (meshes.get(*id), allocator.mesh_vertex_slice(id))
        else {
            continue;
        };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            continue;
        }
        let Some(pipeline) = v
            .layouts
            .get(&mesh.layout)
            .and_then(|id| cache.get_render_pipeline(*id))
        else {
            continue;
        };
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(1, *vertices.buffer.slice(..));
        let instance = i as u32..i as u32 + 1;
        match mesh.buffer_info {
            RenderMeshBufferInfo::Indexed {
                count,
                index_format,
            } => {
                let Some(indices) = allocator.mesh_index_slice(id) else {
                    continue;
                };
                pass.set_index_buffer(*indices.buffer.slice(..), index_format);
                pass.draw_indexed(
                    indices.range.start..indices.range.start + count,
                    vertices.range.start as i32,
                    instance,
                );
            }
            RenderMeshBufferInfo::NonIndexed => pass.draw(vertices.range, instance),
        }
    }
}
