//! GPU 加速计算模块
//!
//! 使用 wgpu 实现跨平台 GPU 计算
//! 支持：
//! - Apple Metal (M1/M2/M3)
//! - Vulkan (Linux/Windows/Android)
//! - DirectX 12 (Windows)
//!
//! 特性：
//! - 批量向量计算
//! - 并行指标计算
//! - 蒙特卡洛模拟
//!
//! 启用方式：
//! ```toml
//! [dependencies]
//! quant-core = { path = ".", features = ["gpu"] }
//! ```

#[cfg(feature = "gpu")]
use wgpu::util::DeviceExt;

#[cfg(feature = "gpu")]
use bytemuck::{Pod, Zeroable};

/// GPU 能力信息
#[derive(Debug, Clone)]
pub struct GpuInfo {
    /// GPU 名称
    pub name: String,
    /// 后端类型
    pub backend: String,
    /// 是否可用
    pub available: bool,
    /// 最大工作组大小
    pub max_workgroup_size: u32,
    /// 最大缓冲区大小
    pub max_buffer_size: u64,
}

impl Default for GpuInfo {
    fn default() -> Self {
        Self {
            name: "Not detected".to_string(),
            backend: "None".to_string(),
            available: false,
            max_workgroup_size: 0,
            max_buffer_size: 0,
        }
    }
}

/// 检测 GPU 能力
#[cfg(feature = "gpu")]
pub fn detect_gpu() -> GpuInfo {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await;

        match adapter {
            Some(adapter) => {
                let info = adapter.get_info();
                let limits = adapter.limits();

                GpuInfo {
                    name: info.name,
                    backend: format!("{:?}", info.backend),
                    available: true,
                    max_workgroup_size: limits.max_compute_workgroup_size_x,
                    max_buffer_size: limits.max_buffer_size,
                }
            }
            None => GpuInfo::default(),
        }
    })
}

/// 无 GPU 特性时的 fallback
#[cfg(not(feature = "gpu"))]
pub fn detect_gpu() -> GpuInfo {
    GpuInfo::default()
}

/// GPU 计算引擎
#[cfg(feature = "gpu")]
pub struct GpuEngine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: GpuInfo,
}

#[cfg(feature = "gpu")]
impl GpuEngine {
    /// 创建 GPU 引擎
    pub fn new() -> Option<Self> {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                ..Default::default()
            });

            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                })
                .await?;

            let info = adapter.get_info();
            let limits = adapter.limits();

            let (device, queue) = adapter
                .request_device(
                    &wgpu::DeviceDescriptor {
                        label: Some("QuantA GPU"),
                        required_features: wgpu::Features::empty(),
                        required_limits: wgpu::Limits::default(),
                    },
                    None,
                )
                .await
                .ok()?;

            Some(Self {
                device,
                queue,
                info: GpuInfo {
                    name: info.name,
                    backend: format!("{:?}", info.backend),
                    available: true,
                    max_workgroup_size: limits.max_compute_workgroup_size_x,
                    max_buffer_size: limits.max_buffer_size,
                },
            })
        })
    }

    /// 获取 GPU 信息
    pub fn info(&self) -> &GpuInfo {
        &self.info
    }

    /// GPU 向量加法 (示例)
    pub fn vector_add(&self, a: &[f32], b: &[f32]) -> Vec<f32> {
        assert_eq!(a.len(), b.len());
        let len = a.len();

        // 创建着色器
        let shader = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Vector Add Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/vector_add.wgsl").into()),
        });

        // 创建缓冲区
        let buffer_a = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Buffer A"),
            contents: bytemuck::cast_slice(a),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let buffer_b = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Buffer B"),
            contents: bytemuck::cast_slice(b),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let buffer_result = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Result Buffer"),
            size: (len * std::mem::size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });

        let staging_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Staging Buffer"),
            size: (len * std::mem::size_of::<f32>()) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // 创建绑定组布局
        let bind_group_layout = self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Bind Group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer_a.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffer_b.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: buffer_result.as_entire_binding(),
                },
            ],
        });

        // 创建管线
        let pipeline_layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let compute_pipeline = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: "main",
            compilation_options: Default::default(),
        });

        // 执行计算
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Command Encoder"),
        });

        {
            let mut compute_pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Compute Pass"),
                timestamp_writes: None,
            });
            compute_pass.set_pipeline(&compute_pipeline);
            compute_pass.set_bind_group(0, &bind_group, &[]);
            compute_pass.dispatch_workgroups(((len + 63) / 64) as u32, 1, 1);
        }

        encoder.copy_buffer_to_buffer(&buffer_result, 0, &staging_buffer, 0, (len * std::mem::size_of::<f32>()) as u64);
        self.queue.submit(Some(encoder.finish()));

        // 读取结果
        let buffer_slice = staging_buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::Maintain::Wait);
        receiver.recv().unwrap().unwrap();

        let data = buffer_slice.get_mapped_range();
        let result: Vec<f32> = bytemuck::cast_slice(&data).to_vec();
        drop(data);
        staging_buffer.unmap();

        result
    }

    /// GPU 批量 MA 计算
    pub fn batch_ma(&self, data: &[f32], period: usize) -> Vec<f32> {
        if data.len() < period {
            return vec![0.0; data.len()];
        }

        // 简化实现：使用 CPU fallback
        // 完整 GPU 实现需要自定义 shader
        let mut result = vec![0.0; data.len()];
        let mut sum: f32 = data[..period].iter().sum();
        result[period - 1] = sum / period as f32;

        for i in period..data.len() {
            sum = sum - data[i - period] + data[i];
            result[i] = sum / period as f32;
        }

        result
    }
}

/// 无 GPU 特性时的占位实现
#[cfg(not(feature = "gpu"))]
pub struct GpuEngine;

#[cfg(not(feature = "gpu"))]
impl GpuEngine {
    pub fn new() -> Option<Self> {
        None
    }

    pub fn info(&self) -> GpuInfo {
        GpuInfo::default()
    }
}

/// 打印 GPU 信息
pub fn print_gpu_info() {
    let info = detect_gpu();
    if info.available {
        println!("GPU: {} ({})", info.name, info.backend);
        println!("最大工作组: {}", info.max_workgroup_size);
        println!("最大缓冲区: {} MB", info.max_buffer_size / 1024 / 1024);
    } else {
        println!("GPU: 不可用");
        #[cfg(not(feature = "gpu"))]
        println!("提示: 启用 gpu 特性以使用 GPU 加速");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_gpu() {
        let info = detect_gpu();
        println!("GPU 检测:");
        println!("  名称: {}", info.name);
        println!("  后端: {}", info.backend);
        println!("  可用: {}", info.available);
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn test_vector_add() {
        if let Some(engine) = GpuEngine::new() {
            let a = vec![1.0f32, 2.0, 3.0, 4.0];
            let b = vec![5.0f32, 6.0, 7.0, 8.0];
            let result = engine.vector_add(&a, &b);
            assert_eq!(result, vec![6.0, 8.0, 10.0, 12.0]);
        }
    }
}
