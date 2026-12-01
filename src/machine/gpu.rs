use super::Source;
use eframe::egui_wgpu::wgpu;

const NVIDIA: u32 = 0x10de;

#[derive(Clone, Debug, PartialEq)]
pub struct CudaDevice {
    pub ordinal: usize,
    pub name: String,
    pub compute: (u32, u32),
    pub sms: u32,
    pub memory: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Adapter {
    pub name: String,
    pub backend: String,
    pub kind: String,
    pub vendor: u32,
    pub driver: String,
    pub max_buffer: u64,
    pub subgroup: (u32, u32),
    pub subgroups: bool,
    pub coop_matrix: bool,
    pub shader_f16: bool,
}

impl Adapter {
    pub fn software(&self) -> bool {
        self.kind == "Cpu"
    }

    pub fn compute_backend(&self) -> bool {
        matches!(self.backend.as_str(), "Vulkan" | "Metal" | "Dx12")
    }

    fn rank(&self) -> u8 {
        match self.kind.as_str() {
            "DiscreteGpu" => 0,
            "IntegratedGpu" => 1,
            _ => 2,
        }
    }

    pub fn subgroup_text(&self) -> String {
        match self.subgroup {
            _ if !self.subgroups => "not supported".into(),
            (a, b) if a == b => format!("{a}"),
            (a, b) => format!("{a} to {b}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gpus {
    pub cuda_library: bool,
    pub cuda_driver: Option<(u32, u32)>,
    pub nvrtc: Option<(u32, u32)>,
    pub kernel_driver: Option<String>,
    pub cuda: Result<Vec<CudaDevice>, String>,
    pub adapters: Vec<Adapter>,
    pub graphics_entry: Option<String>,
    pub nvidia_module: Option<bool>,
}

impl Default for Gpus {
    fn default() -> Self {
        Gpus {
            cuda_library: false,
            cuda_driver: None,
            nvrtc: None,
            kernel_driver: None,
            cuda: Ok(Vec::new()),
            adapters: Vec::new(),
            graphics_entry: None,
            nvidia_module: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Cuda,
    Wgpu(String),
    WgpuSpare(String),
    CoveredByCuda,
    None(String),
}

impl Verdict {
    pub fn text(&self) -> String {
        match self {
            Verdict::Cuda => "the apps will use: CUDA".into(),
            Verdict::Wgpu(b) => format!("the apps will use: wgpu ({b})"),
            Verdict::WgpuSpare(b) => {
                format!("wgpu ({b}) sees it, but the apps pick a stronger card first")
            }
            Verdict::CoveredByCuda => "the apps use CUDA on this machine instead".into(),
            Verdict::None(why) => format!("no usable GPU: {why}"),
        }
    }

    pub fn usable(&self) -> bool {
        matches!(self, Verdict::Cuda | Verdict::Wgpu(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    pub facts: Vec<(&'static str, String)>,
    pub verdict: Verdict,
}

pub fn version((a, b): (u32, u32)) -> String {
    format!("{a}.{b}")
}

impl Gpus {
    pub fn safe_graphics(&self) -> bool {
        self.graphics_entry.as_deref() == Some("safe")
    }

    pub fn devices(&self) -> Vec<Device> {
        let cuda = self.cuda.as_ref().map(|c| c.as_slice()).unwrap_or(&[]);
        let mut out: Vec<Device> = cuda
            .iter()
            .map(|d| Device {
                name: d.name.clone(),
                facts: vec![
                    ("device", format!("CUDA {}", d.ordinal)),
                    ("compute", format!("sm_{}{}, {} SMs", d.compute.0, d.compute.1, d.sms)),
                    ("memory", super::size_text(d.memory)),
                ],
                verdict: Verdict::Cuda,
            })
            .collect();
        let mut adapters: Vec<&Adapter> =
            self.adapters.iter().filter(|a| a.compute_backend()).collect();
        adapters.sort_by_key(|a| (a.software(), a.rank()));
        let mut picked = false;
        for a in adapters {
            if !cuda.is_empty() && a.vendor == NVIDIA {
                continue;
            }
            let verdict = if a.software() {
                Verdict::None(format!("{} is a software renderer on the CPU", short(&a.name)))
            } else if !cuda.is_empty() {
                Verdict::CoveredByCuda
            } else if picked {
                Verdict::WgpuSpare(a.backend.clone())
            } else {
                picked = true;
                Verdict::Wgpu(a.backend.clone())
            };
            let mut facts = vec![("backend", format!("wgpu {}", a.backend))];
            if !a.driver.is_empty() {
                facts.push(("driver", a.driver.clone()));
            }
            facts.push(("max buffer", super::size_text(a.max_buffer)));
            facts.push(("subgroup", a.subgroup_text()));
            facts.push(("matrix ops", if a.coop_matrix { "yes" } else { "no" }.into()));
            out.push(Device { name: a.name.clone(), facts, verdict });
        }
        if out.iter().any(|d| d.verdict.usable()) {
            return out;
        }
        let why = self.why_none();
        for d in &mut out {
            if let Verdict::None(r) = &d.verdict {
                d.verdict = Verdict::None(format!("{r}. {why}"));
            }
        }
        if out.is_empty() {
            out.push(Device {
                name: "no GPU found".into(),
                facts: Vec::new(),
                verdict: Verdict::None(why),
            });
        }
        out
    }

    pub fn why_none(&self) -> String {
        if self.safe_graphics() {
            return "safe graphics is on, so the NVIDIA driver is not loaded. Restart and pick the default entry to use the card.".into();
        }
        if self.cuda_library
            && let Err(e) = &self.cuda
            && !e.contains("CUDA_ERROR_NO_DEVICE")
        {
            return format!("the NVIDIA driver is installed but CUDA did not start ({e})");
        }
        if self.nvidia_module == Some(false)
            && self.kernel_driver.is_none()
            && self.cuda_library
            && self.cuda.is_ok()
        {
            return "the NVIDIA kernel module is not loaded".into();
        }
        if self.cuda_library {
            return "no NVIDIA card and no Vulkan, Metal or DX12 driver for a real GPU was found"
                .into();
        }
        "no Vulkan, Metal or DX12 driver for a real GPU was found".into()
    }

    pub fn summary(&self) -> String {
        let devices = self.devices();
        match devices.iter().find(|d| d.verdict.usable()) {
            Some(d) => format!(
                "{}: {}",
                short(&d.name),
                d.verdict.text().trim_start_matches("the apps will use: ")
            ),
            None => "no usable GPU".into(),
        }
    }

    pub fn stack(&self) -> Vec<(&'static str, String)> {
        let mut out = vec![
            (
                "CUDA driver",
                match (self.cuda_library, self.cuda_driver) {
                    (false, _) => "libcuda not found".into(),
                    (true, Some(v)) => format!("libcuda, CUDA {}", version(v)),
                    (true, None) => "libcuda found, version unreadable".into(),
                },
            ),
            (
                "NVRTC",
                self.nvrtc.map_or("not found, CUDA kernels cannot be built".into(), |v| {
                    format!("{} found", version(v))
                }),
            ),
        ];
        if let Some(k) = &self.kernel_driver {
            out.push(("kernel", k.clone()));
        }
        if let Some(entry) = &self.graphics_entry {
            let text = if entry == "safe" {
                "safe graphics: on, NVIDIA driver kept off".to_string()
            } else {
                format!("{entry} graphics")
            };
            out.push(("boot entry", text));
        }
        out
    }

    pub fn text(&self, out: &mut String) {
        let line = |out: &mut String, k: &str, v: &str| out.push_str(&format!("  {k:<10} {v}\n"));
        for d in self.devices() {
            line(out, "device", &d.name);
            for (k, v) in &d.facts {
                line(out, "", &format!("{k}: {v}"));
            }
            line(out, "", &d.verdict.text());
        }
        for (k, v) in self.stack() {
            line(out, "", &format!("{k}: {v}"));
        }
    }
}

pub fn short(name: &str) -> &str {
    name.split(" (").next().unwrap_or(name)
}

pub fn graphics_entry(cmdline: &str) -> Option<String> {
    cmdline.split_whitespace().find_map(|w| w.strip_prefix("bench.graphics=")).map(str::to_string)
}

pub fn kernel_driver(text: &str) -> Option<String> {
    let line = text.lines().next()?;
    let v = line.split("Kernel Module").nth(1)?.split_whitespace().find(|w| w.contains('.'))?;
    Some(format!("NVIDIA {v}"))
}

pub fn probe(src: &dyn Source) -> Gpus {
    let cmdline = src.read("/proc/cmdline").unwrap_or_default();
    let on_linux = cfg!(target_os = "linux");
    Gpus {
        cuda_library: cuda_present(),
        cuda_driver: cuda_driver(),
        nvrtc: nvrtc_version(),
        kernel_driver: src.read("/proc/driver/nvidia/version").as_deref().and_then(kernel_driver),
        cuda: probe_cuda(),
        adapters: adapters(),
        graphics_entry: graphics_entry(&cmdline),
        nvidia_module: on_linux.then(|| src.exists("/sys/module/nvidia")),
    }
}

fn cuda_present() -> bool {
    unsafe { cudarc::driver::sys::is_culib_present() }
}

fn cuda_driver() -> Option<(u32, u32)> {
    if !cuda_present() {
        return None;
    }
    let mut v = 0;
    let ok = unsafe { cudarc::driver::sys::cuDriverGetVersion(&mut v) }
        == cudarc::driver::sys::CUresult::CUDA_SUCCESS;
    (ok && v > 0).then_some(((v / 1000) as u32, (v % 1000 / 10) as u32))
}

fn nvrtc_version() -> Option<(u32, u32)> {
    if !unsafe { cudarc::nvrtc::sys::is_culib_present() } {
        return None;
    }
    let (mut major, mut minor) = (0, 0);
    let ok = unsafe { cudarc::nvrtc::sys::nvrtcVersion(&mut major, &mut minor) }
        == cudarc::nvrtc::sys::nvrtcResult::NVRTC_SUCCESS;
    ok.then_some((major as u32, minor as u32))
}

fn probe_cuda() -> Result<Vec<CudaDevice>, String> {
    if !cuda_present() {
        return Ok(Vec::new());
    }
    use cudarc::driver::result;
    use cudarc::driver::sys::CUdevice_attribute as A;
    result::init().map_err(|e| format!("{e:?}"))?;
    let count = result::device::get_count().map_err(|e| format!("{e:?}"))? as usize;
    (0..count)
        .map(|ordinal| {
            let dev = result::device::get(ordinal as i32).map_err(|e| format!("{e:?}"))?;
            let attr = |a| unsafe { result::device::get_attribute(dev, a) }.unwrap_or(0) as u32;
            Ok(CudaDevice {
                ordinal,
                name: result::device::get_name(dev).map_err(|e| format!("{e:?}"))?,
                compute: (
                    attr(A::CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR),
                    attr(A::CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MINOR),
                ),
                sms: attr(A::CU_DEVICE_ATTRIBUTE_MULTIPROCESSOR_COUNT),
                memory: unsafe { result::device::total_mem(dev) }.unwrap_or(0) as u64,
            })
        })
        .collect()
}

fn adapters() -> Vec<Adapter> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let found = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    found
        .iter()
        .map(|a| {
            let info = a.get_info();
            let features = a.features();
            let coop = features.contains(wgpu::Features::EXPERIMENTAL_COOPERATIVE_MATRIX)
                && a.cooperative_matrix_properties().iter().any(|c| {
                    c.m_size == 8
                        && c.n_size == 8
                        && c.k_size == 8
                        && c.ab_type == wgpu::CooperativeScalarType::F32
                        && c.cr_type == wgpu::CooperativeScalarType::F32
                });
            let driver = [info.driver.as_str(), info.driver_info.as_str()]
                .into_iter()
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            Adapter {
                name: info.name.clone(),
                backend: format!("{:?}", info.backend),
                kind: format!("{:?}", info.device_type),
                vendor: info.vendor,
                driver,
                max_buffer: a.limits().max_buffer_size,
                subgroup: (info.subgroup_min_size, info.subgroup_max_size),
                subgroups: features.contains(wgpu::Features::SUBGROUP)
                    && info.subgroup_min_size > 0,
                coop_matrix: coop,
                shader_f16: features.contains(wgpu::Features::SHADER_F16),
            }
        })
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn llvmpipe() -> Adapter {
        Adapter {
            name: "llvmpipe (LLVM 19.1.7, 256 bits)".into(),
            backend: "Vulkan".into(),
            kind: "Cpu".into(),
            vendor: 0x10005,
            driver: "llvmpipe Mesa 25.0.7".into(),
            max_buffer: 1 << 31,
            subgroup: (8, 8),
            subgroups: true,
            coop_matrix: false,
            shader_f16: true,
        }
    }

    pub fn rtx(ordinal: usize) -> CudaDevice {
        CudaDevice {
            ordinal,
            name: "NVIDIA RTX PRO 6000 Blackwell Max-Q Workstation Edition".into(),
            compute: (12, 0),
            sms: 188,
            memory: 95 << 30,
        }
    }

    pub fn workstation() -> Gpus {
        let nvidia_vk = Adapter {
            name: "NVIDIA RTX PRO 6000 Blackwell Max-Q Workstation Edition".into(),
            kind: "DiscreteGpu".into(),
            vendor: NVIDIA,
            coop_matrix: true,
            subgroup: (32, 32),
            ..llvmpipe()
        };
        Gpus {
            cuda_library: true,
            cuda_driver: Some((13, 0)),
            nvrtc: Some((13, 0)),
            kernel_driver: Some("NVIDIA 580.95.05".into()),
            cuda: Ok(vec![rtx(0), rtx(1)]),
            adapters: vec![nvidia_vk, llvmpipe()],
            graphics_entry: None,
            nvidia_module: Some(true),
        }
    }

    pub fn virtio(entry: &str) -> Gpus {
        Gpus {
            adapters: vec![llvmpipe()],
            graphics_entry: Some(entry.into()),
            nvidia_module: Some(false),
            ..Gpus::default()
        }
    }

    #[test]
    fn nvidia_cards_are_used_through_cuda_and_their_vulkan_twins_are_not_listed_again() {
        let d = workstation().devices();
        let names: Vec<_> = d.iter().map(|d| (d.name.as_str(), d.verdict.text())).collect();
        assert_eq!(d.len(), 3, "{names:?}");
        assert_eq!(d[0].verdict, Verdict::Cuda);
        assert_eq!(d[1].verdict, Verdict::Cuda);
        assert_eq!(d[0].facts[1].1, "sm_120, 188 SMs");
        assert!(matches!(d[2].verdict, Verdict::None(_)));
        assert!(d[2].verdict.text().contains("llvmpipe is a software renderer"));
        assert_eq!(
            workstation().summary(),
            "NVIDIA RTX PRO 6000 Blackwell Max-Q Workstation Edition: CUDA"
        );
    }

    #[test]
    fn a_vm_with_only_llvmpipe_says_no_usable_gpu_and_why() {
        let g = virtio("default");
        let d = g.devices();
        assert_eq!(d.len(), 1);
        assert_eq!(
            d[0].verdict.text(),
            "no usable GPU: llvmpipe is a software renderer on the CPU. no Vulkan, Metal or DX12 driver for a real GPU was found"
        );
        assert_eq!(g.summary(), "no usable GPU");
    }

    #[test]
    fn safe_graphics_is_named_as_the_reason_and_shown_in_the_stack() {
        let g = virtio("safe");
        assert!(g.devices()[0].verdict.text().contains("safe graphics is on"));
        assert!(
            g.stack().iter().any(|(k, v)| *k == "boot entry" && v.starts_with("safe graphics: on"))
        );
    }

    #[test]
    fn without_cuda_the_discrete_card_is_picked_before_the_integrated_one() {
        let amd = Adapter {
            name: "AMD Radeon RX 7900".into(),
            kind: "DiscreteGpu".into(),
            vendor: 0x1002,
            ..llvmpipe()
        };
        let intel = Adapter {
            name: "Intel UHD 770".into(),
            kind: "IntegratedGpu".into(),
            vendor: 0x8086,
            ..llvmpipe()
        };
        let g = Gpus { adapters: vec![intel, amd], ..Gpus::default() };
        let d = g.devices();
        assert_eq!(d[0].name, "AMD Radeon RX 7900");
        assert_eq!(d[0].verdict, Verdict::Wgpu("Vulkan".into()));
        assert_eq!(d[1].verdict, Verdict::WgpuSpare("Vulkan".into()));
    }

    #[test]
    fn a_vm_with_the_nvidia_library_but_no_card_is_not_blamed_on_cuda() {
        let g = Gpus {
            cuda_library: true,
            cuda: Err(
                "DriverError(CUDA_ERROR_NO_DEVICE, \"no CUDA-capable device is detected\")".into()
            ),
            adapters: vec![llvmpipe(), Adapter { backend: "Gl".into(), ..llvmpipe() }],
            ..virtio("default")
        };
        let d = g.devices();
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(
            d[0].verdict.text(),
            "no usable GPU: llvmpipe is a software renderer on the CPU. no NVIDIA card and no Vulkan, Metal or DX12 driver for a real GPU was found"
        );
    }

    #[test]
    fn a_cuda_start_failure_is_the_reason_when_nothing_else_works() {
        let g = Gpus {
            cuda_library: true,
            cuda: Err("CUDA_ERROR_NOT_INITIALIZED".into()),
            ..Gpus::default()
        };
        let d = g.devices();
        assert_eq!(d[0].name, "no GPU found");
        assert!(d[0].verdict.text().contains("CUDA did not start (CUDA_ERROR_NOT_INITIALIZED)"));
    }

    #[test]
    fn the_boot_entry_and_kernel_driver_are_read_from_proc() {
        assert_eq!(
            graphics_entry("quiet bench.graphics=safe module_blacklist=nvidia"),
            Some("safe".into())
        );
        assert_eq!(graphics_entry("quiet"), None);
        let v = "NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  580.95.05  Release Build  (dvs-builder@U16-I1-N08-12-1)  Tue Sep 30 2025\nGCC version:  gcc version 14.2.0\n";
        assert_eq!(kernel_driver(v), Some("NVIDIA 580.95.05".into()));
    }
}
