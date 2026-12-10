use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{implement, BSTR, Interface};
use windows::Win32::Foundation::{HWND, RECT, S_OK};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SAMPLER_DESC,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STATFLAG_NONAME,
    STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice3, IDXGIFactory2, IDXGISwapChain1, DXGI_MWA_NO_ALT_ENTER,
    DXGI_MWA_NO_WINDOW_CHANGES, DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFMediaEngine, IMFMediaEngineClassFactory,
    IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, IMFDXGIDeviceManager, MFARGB,
    MFCreateAttributes, MFCreateDXGIDeviceManager, MFStartup, MFVideoNormalizedRect,
    MFSTARTUP_NOSOCKET, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_DXGI_MANAGER,
    MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_VERSION,
};

enum Cmd {
    Play {
        wall: isize,
        path: PathBuf,
        sw: i32,
        sh: i32,
        fit: u8,
        speed: u32,
        volume: u32,
    },
    Pause(bool),
    Apply {
        fit: u8,
        speed: u32,
        volume: u32,
    },
    Stop,
}

static TX: OnceLock<Sender<Cmd>> = OnceLock::new();

fn tx() -> &'static Sender<Cmd> {
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || render_thread(rx));
        tx
    })
}

pub unsafe fn init_mf() {
    let _ = tx();
}

pub unsafe fn stop() {
    if let Some(t) = TX.get() {
        let _ = t.send(Cmd::Stop);
    }
}

pub unsafe fn play(wall: isize, path: &Path, sw: i32, sh: i32, fit: u8, speed: u32, volume: u32) -> bool {
    let _ = tx().send(Cmd::Play {
        wall,
        path: path.to_path_buf(),
        sw,
        sh,
        fit,
        speed,
        volume,
    });
    true
}

pub unsafe fn set_paused(paused: bool) {
    if let Some(t) = TX.get() {
        let _ = t.send(Cmd::Pause(paused));
    }
}

pub unsafe fn apply(fit: u8, speed: u32, volume: u32) {
    if let Some(t) = TX.get() {
        let _ = t.send(Cmd::Apply { fit, speed, volume });
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify;
impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, _event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        Ok(())
    }
}

struct Gpu {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dxgi_mgr: IMFDXGIDeviceManager,
}

const VS_BC: &[u8] = &[
    0x44,0x58,0x42,0x43,0x16,0xB1,0xC7,0xD9,0xCB,0xD9,0xDC,0x25,0xB8,0xB9,0x47,0x26,0x95,0xA2,0xB6,0x90,
    0x01,0x00,0x00,0x00,0xA8,0x02,0x00,0x00,0x05,0x00,0x00,0x00,0x34,0x00,0x00,0x00,0x80,0x00,0x00,0x00,
    0xB4,0x00,0x00,0x00,0x0C,0x01,0x00,0x00,0x2C,0x02,0x00,0x00,0x52,0x44,0x45,0x46,0x44,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x1C,0x00,0x00,0x00,0x00,0x04,0xFE,0xFF,
    0x00,0x81,0x00,0x00,0x1C,0x00,0x00,0x00,0x4D,0x69,0x63,0x72,0x6F,0x73,0x6F,0x66,0x74,0x20,0x28,0x52,
    0x29,0x20,0x48,0x4C,0x53,0x4C,0x20,0x53,0x68,0x61,0x64,0x65,0x72,0x20,0x43,0x6F,0x6D,0x70,0x69,0x6C,
    0x65,0x72,0x20,0x31,0x30,0x2E,0x31,0x00,0x49,0x53,0x47,0x4E,0x2C,0x00,0x00,0x00,0x01,0x00,0x00,0x00,
    0x08,0x00,0x00,0x00,0x20,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x06,0x00,0x00,0x00,0x01,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x01,0x01,0x00,0x00,0x53,0x56,0x5F,0x56,0x65,0x72,0x74,0x65,0x78,0x49,0x44,0x00,
    0x4F,0x53,0x47,0x4E,0x50,0x00,0x00,0x00,0x02,0x00,0x00,0x00,0x08,0x00,0x00,0x00,0x38,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x03,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x0F,0x00,0x00,0x00,
    0x44,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x03,0x00,0x00,0x00,0x01,0x00,0x00,0x00,
    0x03,0x0C,0x00,0x00,0x53,0x56,0x5F,0x50,0x6F,0x73,0x69,0x74,0x69,0x6F,0x6E,0x00,0x54,0x45,0x58,0x43,
    0x4F,0x4F,0x52,0x44,0x00,0xAB,0xAB,0xAB,0x53,0x48,0x44,0x52,0x18,0x01,0x00,0x00,0x40,0x00,0x01,0x00,
    0x46,0x00,0x00,0x00,0x60,0x00,0x00,0x04,0x12,0x10,0x10,0x00,0x00,0x00,0x00,0x00,0x06,0x00,0x00,0x00,
    0x67,0x00,0x00,0x04,0xF2,0x20,0x10,0x00,0x00,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x65,0x00,0x00,0x03,
    0x32,0x20,0x10,0x00,0x01,0x00,0x00,0x00,0x68,0x00,0x00,0x02,0x01,0x00,0x00,0x00,0x29,0x00,0x00,0x07,
    0x12,0x00,0x10,0x00,0x00,0x00,0x00,0x00,0x0A,0x10,0x10,0x00,0x00,0x00,0x00,0x00,0x01,0x40,0x00,0x00,
    0x01,0x00,0x00,0x00,0x01,0x00,0x00,0x07,0x12,0x00,0x10,0x00,0x00,0x00,0x00,0x00,0x0A,0x00,0x10,0x00,
    0x00,0x00,0x00,0x00,0x01,0x40,0x00,0x00,0x02,0x00,0x00,0x00,0x01,0x00,0x00,0x07,0x42,0x00,0x10,0x00,
    0x00,0x00,0x00,0x00,0x0A,0x10,0x10,0x00,0x00,0x00,0x00,0x00,0x01,0x40,0x00,0x00,0x02,0x00,0x00,0x00,
    0x56,0x00,0x00,0x05,0x32,0x00,0x10,0x00,0x00,0x00,0x00,0x00,0x86,0x00,0x10,0x00,0x00,0x00,0x00,0x00,
    0x32,0x00,0x00,0x0F,0x32,0x20,0x10,0x00,0x00,0x00,0x00,0x00,0x46,0x00,0x10,0x00,0x00,0x00,0x00,0x00,
    0x02,0x40,0x00,0x00,0x00,0x00,0x00,0x40,0x00,0x00,0x00,0xC0,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x02,0x40,0x00,0x00,0x00,0x00,0x80,0xBF,0x00,0x00,0x80,0x3F,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x36,0x00,0x00,0x05,0x32,0x20,0x10,0x00,0x01,0x00,0x00,0x00,0x46,0x00,0x10,0x00,0x00,0x00,0x00,0x00,
    0x36,0x00,0x00,0x08,0xC2,0x20,0x10,0x00,0x00,0x00,0x00,0x00,0x02,0x40,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x80,0x3F,0x3E,0x00,0x00,0x01,0x53,0x54,0x41,0x54,
    0x74,0x00,0x00,0x00,0x08,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x03,0x00,0x00,0x00,
    0x01,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x02,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x02,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
];

const PS_BC: &[u8] = &[
    0x44,0x58,0x42,0x43,0xD3,0x27,0x1D,0x95,0x9A,0xBE,0xA0,0x78,0x5D,0xD7,0x29,0x0D,0xB8,0x1E,0x5E,0xD5,
    0x01,0x00,0x00,0x00,0x94,0x03,0x00,0x00,0x05,0x00,0x00,0x00,0x34,0x00,0x00,0x00,0x8C,0x01,0x00,0x00,
    0xE4,0x01,0x00,0x00,0x18,0x02,0x00,0x00,0x18,0x03,0x00,0x00,0x52,0x44,0x45,0x46,0x50,0x01,0x00,0x00,
    0x01,0x00,0x00,0x00,0xB4,0x00,0x00,0x00,0x04,0x00,0x00,0x00,0x1C,0x00,0x00,0x00,0x00,0x04,0xFF,0xFF,
    0x00,0x81,0x00,0x00,0x28,0x01,0x00,0x00,0x9C,0x00,0x00,0x00,0x03,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0xA1,0x00,0x00,0x00,
    0x02,0x00,0x00,0x00,0x05,0x00,0x00,0x00,0x04,0x00,0x00,0x00,0xFF,0xFF,0xFF,0xFF,0x00,0x00,0x00,0x00,
    0x01,0x00,0x00,0x00,0x0D,0x00,0x00,0x00,0xA6,0x00,0x00,0x00,0x02,0x00,0x00,0x00,0x05,0x00,0x00,0x00,
    0x04,0x00,0x00,0x00,0xFF,0xFF,0xFF,0xFF,0x01,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x0D,0x00,0x00,0x00,
    0xAB,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x73,0x61,0x6D,0x70,0x00,0x74,0x65,0x78,
    0x41,0x00,0x74,0x65,0x78,0x42,0x00,0x50,0x61,0x72,0x61,0x6D,0x73,0x00,0xAB,0xAB,0xAB,0x00,0x00,0x00,
    0x02,0x00,0x00,0x00,0xCC,0x00,0x00,0x00,0x10,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0xFC,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x04,0x00,0x00,0x00,0x02,0x00,0x00,0x00,0x04,0x01,0x00,0x00,
    0x00,0x00,0x00,0x00,0x14,0x01,0x00,0x00,0x04,0x00,0x00,0x00,0x0C,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x18,0x01,0x00,0x00,0x00,0x00,0x00,0x00,0x61,0x6C,0x70,0x68,0x61,0x00,0xAB,0xAB,0x00,0x00,0x03,0x00,
    0x01,0x00,0x01,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x70,0x61,0x64,0x00,0x01,0x00,0x03,0x00,
    0x01,0x00,0x03,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x4D,0x69,0x63,0x72,0x6F,0x73,0x6F,0x66,
    0x74,0x20,0x28,0x52,0x29,0x20,0x48,0x4C,0x53,0x4C,0x20,0x53,0x68,0x61,0x64,0x65,0x72,0x20,0x43,0x6F,
    0x6D,0x70,0x69,0x6C,0x65,0x72,0x20,0x31,0x30,0x2E,0x31,0x00,0x49,0x53,0x47,0x4E,0x50,0x00,0x00,0x00,
    0x02,0x00,0x00,0x00,0x08,0x00,0x00,0x00,0x38,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x01,0x00,0x00,0x00,
    0x03,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x0F,0x00,0x00,0x00,0x44,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x03,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x03,0x03,0x00,0x00,0x53,0x56,0x5F,0x50,
    0x6F,0x73,0x69,0x74,0x69,0x6F,0x6E,0x00,0x54,0x45,0x58,0x43,0x4F,0x4F,0x52,0x44,0x00,0xAB,0xAB,0xAB,
    0x4F,0x53,0x47,0x4E,0x2C,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x08,0x00,0x00,0x00,0x20,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x03,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x0F,0x00,0x00,0x00,
    0x53,0x56,0x5F,0x54,0x61,0x72,0x67,0x65,0x74,0x00,0xAB,0xAB,0x53,0x48,0x44,0x52,0xF8,0x00,0x00,0x00,
    0x40,0x00,0x00,0x00,0x3E,0x00,0x00,0x00,0x59,0x00,0x00,0x04,0x46,0x8E,0x20,0x00,0x00,0x00,0x00,0x00,
    0x01,0x00,0x00,0x00,0x5A,0x00,0x00,0x03,0x00,0x60,0x10,0x00,0x00,0x00,0x00,0x00,0x58,0x18,0x00,0x04,
    0x00,0x70,0x10,0x00,0x00,0x00,0x00,0x00,0x55,0x55,0x00,0x00,0x58,0x18,0x00,0x04,0x00,0x70,0x10,0x00,
    0x01,0x00,0x00,0x00,0x55,0x55,0x00,0x00,0x62,0x10,0x00,0x03,0x32,0x10,0x10,0x00,0x01,0x00,0x00,0x00,
    0x65,0x00,0x00,0x03,0xF2,0x20,0x10,0x00,0x00,0x00,0x00,0x00,0x68,0x00,0x00,0x02,0x02,0x00,0x00,0x00,
    0x45,0x00,0x00,0x09,0xF2,0x00,0x10,0x00,0x00,0x00,0x00,0x00,0x46,0x10,0x10,0x00,0x01,0x00,0x00,0x00,
    0x46,0x7E,0x10,0x00,0x01,0x00,0x00,0x00,0x00,0x60,0x10,0x00,0x00,0x00,0x00,0x00,0x45,0x00,0x00,0x09,
    0xF2,0x00,0x10,0x00,0x01,0x00,0x00,0x00,0x46,0x10,0x10,0x00,0x01,0x00,0x00,0x00,0x46,0x7E,0x10,0x00,
    0x00,0x00,0x00,0x00,0x00,0x60,0x10,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x08,0xF2,0x00,0x10,0x00,
    0x00,0x00,0x00,0x00,0x46,0x0E,0x10,0x00,0x00,0x00,0x00,0x00,0x46,0x0E,0x10,0x80,0x41,0x00,0x00,0x00,
    0x01,0x00,0x00,0x00,0x32,0x00,0x00,0x0A,0xF2,0x20,0x10,0x00,0x00,0x00,0x00,0x00,0x06,0x80,0x20,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x46,0x0E,0x10,0x00,0x00,0x00,0x00,0x00,0x46,0x0E,0x10,0x00,
    0x01,0x00,0x00,0x00,0x3E,0x00,0x00,0x01,0x53,0x54,0x41,0x54,0x74,0x00,0x00,0x00,0x05,0x00,0x00,0x00,
    0x02,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x02,0x00,0x00,0x00,0x02,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x01,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x02,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
    0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00,
];

struct Bridge {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    samp: ID3D11SamplerState,
    cb: ID3D11Buffer,
    wic: IWICImagingFactory,
    tex_live: Option<ID3D11Texture2D>,
    srv_live: Option<ID3D11ShaderResourceView>,
    tex_cache: Option<ID3D11Texture2D>,
    srv_cache: Option<ID3D11ShaderResourceView>,
    staging: Option<ID3D11Texture2D>,
    last_idx: Option<usize>,
}

impl Bridge {
    unsafe fn ensure_live(&mut self, device: &ID3D11Device, sw: i32, sh: i32) -> bool {
        if self.tex_live.is_some() && self.srv_live.is_some() {
            return true;
        }
        if let Some((t, s)) = create_tex_srv(device, sw, sh, true) {
            self.tex_live = Some(t);
            self.srv_live = Some(s);
            true
        } else {
            false
        }
    }

    unsafe fn ensure_cache_tex(&mut self, device: &ID3D11Device, sw: i32, sh: i32) -> bool {
        if self.tex_cache.is_some() && self.srv_cache.is_some() {
            return true;
        }
        if let Some((t, s)) = create_tex_srv(device, sw, sh, false) {
            self.tex_cache = Some(t);
            self.srv_cache = Some(s);
            true
        } else {
            false
        }
    }

    unsafe fn ensure_staging(&mut self, device: &ID3D11Device, sw: i32, sh: i32) -> Option<&ID3D11Texture2D> {
        if self.staging.is_none() {
            let tdesc = D3D11_TEXTURE2D_DESC {
                Width: sw.max(1) as u32,
                Height: sh.max(1) as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut tex = None;
            device.CreateTexture2D(&tdesc, None, Some(&mut tex)).ok()?;
            self.staging = tex;
        }
        self.staging.as_ref()
    }

    fn release_work(&mut self) {
        self.tex_live = None;
        self.srv_live = None;
        self.tex_cache = None;
        self.srv_cache = None;
        self.staging = None;
        self.last_idx = None;
    }
}

unsafe fn create_tex_srv(device: &ID3D11Device, sw: i32, sh: i32, rt: bool) -> Option<(ID3D11Texture2D, ID3D11ShaderResourceView)> {
    let bind = if rt {
        D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0
    } else {
        D3D11_BIND_SHADER_RESOURCE.0
    };
    let tdesc = D3D11_TEXTURE2D_DESC {
        Width: sw.max(1) as u32,
        Height: sh.max(1) as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind as u32,
        ..Default::default()
    };
    let mut tex = None;
    device.CreateTexture2D(&tdesc, None, Some(&mut tex)).ok()?;
    let tex = tex?;
    let mut srv = None;
    device.CreateShaderResourceView(&tex, None, Some(&mut srv)).ok()?;
    Some((tex, srv?))
}

unsafe fn create_bridge(device: &ID3D11Device) -> Option<Bridge> {
    let mut vs = None;
    let mut ps = None;
    device.CreateVertexShader(VS_BC, None, Some(&mut vs)).ok()?;
    device.CreatePixelShader(PS_BC, None, Some(&mut ps)).ok()?;
    let sdesc = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let mut samp = None;
    device.CreateSamplerState(&sdesc, Some(&mut samp)).ok()?;
    let cdesc = D3D11_BUFFER_DESC {
        ByteWidth: 16,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut cb = None;
    device.CreateBuffer(&cdesc, None, Some(&mut cb)).ok()?;
    let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    Some(Bridge {
        vs: vs?,
        ps: ps?,
        samp: samp?,
        cb: cb?,
        wic,
        tex_live: None,
        srv_live: None,
        tex_cache: None,
        srv_cache: None,
        staging: None,
        last_idx: None,
    })
}

unsafe fn encode_bgra_jpeg(wic: &IWICImagingFactory, data: *const u8, pitch: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    let stream = CreateStreamOnHGlobal(Default::default(), true).ok()?;
    let enc = wic.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null()).ok()?;
    enc.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;
    let mut frame = None;
    enc.CreateNewFrame(&mut frame, std::ptr::null_mut()).ok()?;
    let frame = frame?;
    frame.Initialize(None).ok()?;
    frame.SetSize(w, h).ok()?;
    let mut fmt = GUID_WICPixelFormat32bppBGRA;
    frame.SetPixelFormat(&mut fmt).ok()?;
    let slice = std::slice::from_raw_parts(data, (pitch * h) as usize);
    frame.WritePixels(h, pitch, slice).ok()?;
    frame.Commit().ok()?;
    enc.Commit().ok()?;

    let mut stat = STATSTG::default();
    stream.Stat(&mut stat, STATFLAG_NONAME).ok()?;
    let len = stat.cbSize as usize;
    if len == 0 {
        return None;
    }
    let _ = stream.Seek(0, STREAM_SEEK_SET, None);
    let mut out = vec![0u8; len];
    let mut read = 0u32;
    let _ = stream.Read(out.as_mut_ptr() as *mut _, len as u32, Some(&mut read));
    out.truncate(read as usize);
    Some(out)
}

unsafe fn decode_jpeg_to_tex(
    wic: &IWICImagingFactory,
    ctx: &ID3D11DeviceContext,
    tex: &ID3D11Texture2D,
    jpg: &[u8],
    w: u32,
    h: u32,
) -> bool {
    let Ok(stream) = CreateStreamOnHGlobal(Default::default(), true) else { return false };
    let mut written = 0u32;
    if stream.Write(jpg.as_ptr() as *const _, jpg.len() as u32, Some(&mut written)).is_err() {
        return false;
    }
    let _ = stream.Seek(0, STREAM_SEEK_SET, None);
    let Ok(dec) = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand) else {
        return false;
    };
    let Ok(frame) = dec.GetFrame(0) else { return false };
    let Ok(conv) = wic.CreateFormatConverter() else { return false };
    if conv
        .Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )
        .is_err()
    {
        return false;
    }
    let stride = w * 4;
    let mut buf = vec![0u8; (stride * h) as usize];
    if conv.CopyPixels(std::ptr::null(), stride, &mut buf).is_err() {
        return false;
    }
    ctx.UpdateSubresource(tex, 0, None, buf.as_ptr() as *const _, stride, 0);
    true
}

unsafe fn draw_mix(
    gpu: &Gpu,
    b: &Bridge,
    srv_a: &ID3D11ShaderResourceView,
    srv_b: &ID3D11ShaderResourceView,
    back: &ID3D11Texture2D,
    sw: i32,
    sh: i32,
    alpha: f32,
) {
    let mut rtv: Option<ID3D11RenderTargetView> = None;
    if gpu.device.CreateRenderTargetView(back, None, Some(&mut rtv)).is_err() {
        return;
    }
    let Some(rtv) = rtv else { return };
    let a = alpha.clamp(0.0, 1.0);
    let s_alpha = a * a * a * (a * (a * 6.0 - 15.0) + 10.0);
    let data = [s_alpha, 0.0f32, 0.0, 0.0];
    gpu.ctx.UpdateSubresource(&b.cb, 0, None, data.as_ptr() as *const _, 0, 0);
    let vp = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: sw as f32, Height: sh as f32, MinDepth: 0.0, MaxDepth: 1.0 };
    gpu.ctx.OMSetRenderTargets(Some(&[Some(rtv)]), None);
    gpu.ctx.RSSetViewports(Some(&[vp]));
    gpu.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    gpu.ctx.VSSetShader(&b.vs, None);
    gpu.ctx.PSSetShader(&b.ps, None);
    gpu.ctx.PSSetConstantBuffers(0, Some(&[Some(b.cb.clone())]));
    gpu.ctx.PSSetSamplers(0, Some(&[Some(b.samp.clone())]));
    gpu.ctx.PSSetShaderResources(0, Some(&[Some(srv_a.clone()), Some(srv_b.clone())]));
    gpu.ctx.Draw(3, 0);
    gpu.ctx.PSSetShaderResources(0, Some(&[None, None]));
}

fn cache_idx_at(cache: &[(f64, Vec<u8>)], t: f64) -> Option<usize> {
    if cache.is_empty() {
        return None;
    }
    let mut best = 0usize;
    let mut best_d = (cache[0].0 - t).abs();
    for (i, (ct, _)) in cache.iter().enumerate().skip(1) {
        let d = (*ct - t).abs();
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    Some(best)
}

unsafe fn create_gpu() -> Option<Gpu> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut dev: Option<ID3D11Device> = None;
    let mut ctx: Option<ID3D11DeviceContext> = None;
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
    if D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        Default::default(),
        flags,
        Some(&levels),
        D3D11_SDK_VERSION,
        Some(&mut dev),
        None,
        Some(&mut ctx),
    )
    .is_err()
    {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .ok()?;
    }
    let (device, ctx) = (dev?, ctx?);
    if let Ok(mt) = device.cast::<ID3D11Multithread>() {
        let _ = mt.SetMultithreadProtected(true);
    }
    let mut token = 0u32;
    let mut mgr: Option<IMFDXGIDeviceManager> = None;
    MFCreateDXGIDeviceManager(&mut token, &mut mgr).ok()?;
    let dxgi_mgr = mgr?;
    dxgi_mgr.ResetDevice(&device, token).ok()?;
    Some(Gpu { device, ctx, dxgi_mgr })
}

unsafe fn create_swapchain(device: &ID3D11Device, wall: isize, sw: i32, sh: i32) -> Option<IDXGISwapChain1> {
    let dxgi_dev: IDXGIDevice = device.cast().ok()?;
    let adapter = dxgi_dev.GetAdapter().ok()?;
    let factory: IDXGIFactory2 = adapter.GetParent().ok()?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: sw.max(1) as u32,
        Height: sh.max(1) as u32,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        Flags: 0,
    };
    let sc = factory
        .CreateSwapChainForHwnd(device, HWND(wall as _), &desc, None, None)
        .ok()?;
    let _ = factory.MakeWindowAssociation(
        HWND(wall as _),
        DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES,
    );
    Some(sc)
}

unsafe fn create_engine(gpu: &Gpu, url: &str, speed: u32, volume: u32, autoplay: bool) -> Option<IMFMediaEngine> {
    let factory: IMFMediaEngineClassFactory =
        CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 4).ok()?;
    let attrs = attrs?;
    attrs
        .SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)
        .ok()?;
    attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &gpu.dxgi_mgr).ok()?;
    let notify: IMFMediaEngineNotify = Notify.into();
    attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify).ok()?;

    let engine = factory.CreateInstance(0, &attrs).ok()?;
    let _ = engine.SetLoop(true);
    let _ = engine.SetAutoPlay(autoplay);
    let _ = engine.SetPlaybackRate(speed as f64 / 100.0);
    if autoplay {
        let _ = engine.SetMuted(volume == 0);
        let _ = engine.SetVolume(volume as f64 / 100.0);
    } else {
        let _ = engine.SetMuted(true);
        let _ = engine.SetVolume(0.0);
    }
    engine.SetSource(&BSTR::from(url)).ok()?;
    if autoplay {
        let _ = engine.Play();
    } else {
        let _ = engine.Load();
    }
    Some(engine)
}

unsafe fn calc_rects(engine: &IMFMediaEngine, sw: i32, sh: i32, fit: u8) -> Option<(MFVideoNormalizedRect, RECT)> {
    let (mut vw, mut vh) = (0u32, 0u32);
    let _ = engine.GetNativeVideoSize(Some(&mut vw), Some(&mut vh));
    if vw == 0 || vh == 0 || sw <= 0 || sh <= 0 {
        return None;
    }
    let mut src = MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
    let mut dst = RECT { left: 0, top: 0, right: sw, bottom: sh };
    let va = vw as f32 / vh as f32;
    let sa = sw as f32 / sh as f32;
    match fit {
        0 => {
            if va > sa {
                let keep = sa / va;
                let pad = (1.0 - keep) * 0.5;
                src.left = pad;
                src.right = 1.0 - pad;
            } else if sa > va {
                let keep = va / sa;
                let pad = (1.0 - keep) * 0.5;
                src.top = pad;
                src.bottom = 1.0 - pad;
            }
        }
        1 => {
            if va > sa {
                let h = (sw as f32 / va) as i32;
                dst.top = (sh - h) / 2;
                dst.bottom = dst.top + h;
            } else {
                let w = (sh as f32 * va) as i32;
                dst.left = (sw - w) / 2;
                dst.right = dst.left + w;
            }
        }
        _ => {}
    }
    Some((src, dst))
}

#[inline]
unsafe fn tick_video(eng: &IMFMediaEngine, last_pts: i64) -> Option<i64> {
    let mut pts: i64 = i64::MIN;
    let hr = (Interface::vtable(eng).OnVideoStreamTick)(Interface::as_raw(eng), &mut pts);
    // StarPaper: comprobar S_OK Y que pts cambie respecto al último frame (evita duplicados y tirones en GPU)
    if hr == S_OK && pts != last_pts {
        Some(pts)
    } else {
        None
    }
}

fn shutdown_engine(e: &mut Option<IMFMediaEngine>) {
    if let Some(eng) = e.take() {
        unsafe {
            let _ = eng.Pause();
            let _ = eng.Shutdown();
        }
    }
}

fn trim_process(gpu: &Gpu) {
    unsafe {
        if let Ok(d3) = gpu.device.cast::<IDXGIDevice3>() {
            d3.Trim();
        }
        windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            0,
        );
    }
}

fn is_still_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp"))
        .unwrap_or(false)
}

struct RenderState {
    gpu: Gpu,
    sc: Option<IDXGISwapChain1>,
    bridge: Option<Bridge>,
    cache: Vec<(f64, Vec<u8>)>,
    cache_done: bool,
    last_cap_cur: f64,
    bridging: bool,
    loop_wrapped: bool,
    handoff_start: Option<Instant>,
    bridge_start: Instant,
    bridge_dur: f64,
    bridge_peak_cur: f64,
    wrapped_pos_seen: bool,
    active: Option<IMFMediaEngine>,
    last_url: String,
    is_still: bool,
    trim_frames: u32,
    saved_pos: f64,
    wall: isize,
    sw: i32,
    sh: i32,
    fit: u8,
    speed: u32,
    volume: u32,
    paused: bool,
    last_pts: i64,
}

impl RenderState {
    unsafe fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play { wall, path, sw, sh, fit, speed, volume } => {
                shutdown_engine(&mut self.active);
                let size_changed = self.wall != wall || self.sw != sw || self.sh != sh;
                self.wall = wall;
                self.sw = sw;
                self.sh = sh;
                self.fit = fit;
                self.speed = speed;
                self.volume = volume;
                self.paused = false;
                self.trim_frames = 0;
                self.cache.clear();
                self.cache_done = false;
                self.last_cap_cur = -1.0;
                self.bridging = false;
                self.loop_wrapped = false;
                self.handoff_start = None;
                self.wrapped_pos_seen = false;
                self.last_pts = -1;
                self.saved_pos = 0.0;
                self.is_still = is_still_ext(&path);
                if self.sc.is_none() || size_changed {
                    self.sc = None;
                    self.sc = create_swapchain(&self.gpu.device, wall, sw, sh);
                    self.bridge = None;
                }
                if !self.is_still && self.bridge.is_none() {
                    self.bridge = create_bridge(&self.gpu.device);
                }
                self.last_url = format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
                self.active = create_engine(&self.gpu, &self.last_url, speed, volume, true);
            }
            Cmd::Pause(p) => {
                self.paused = p;
                if p && self.last_pts == -1 {
                    return;
                }
                if p {
                    if let Some(eng) = &self.active {
                        let _ = eng.Pause();
                    }
                    self.bridging = false;
                    self.loop_wrapped = false;
                    self.handoff_start = None;
                    self.wrapped_pos_seen = false;
                    if let Some(b) = &mut self.bridge {
                        b.release_work();
                    }
                    trim_process(&self.gpu);
                } else if !self.is_still {
                    if self.bridge.is_none() {
                        self.bridge = create_bridge(&self.gpu.device);
                    }
                    if let Some(eng) = &self.active {
                        let _ = eng.Play();
                    } else if !self.last_url.is_empty() {
                        let eng = create_engine(&self.gpu, &self.last_url, self.speed, self.volume, true);
                        if let Some(e) = &eng {
                            if self.saved_pos > 0.1 {
                                let _ = e.SetCurrentTime(self.saved_pos);
                            }
                        }
                        self.active = eng;
                    }
                    self.trim_frames = 0;
                }
            }
            Cmd::Apply { fit, speed, volume } => {
                let fit_changed = self.fit != fit;
                self.fit = fit;
                self.speed = speed;
                self.volume = volume;
                if fit_changed {
                    self.cache.clear();
                    if let Some(b) = &mut self.bridge {
                        b.release_work();
                    }
                    self.cache_done = false;
                    self.last_cap_cur = -1.0;
                    self.bridging = false;
                    self.loop_wrapped = false;
                    self.handoff_start = None;
                    self.wrapped_pos_seen = false;
                }
                if let Some(eng) = &self.active {
                    let _ = eng.SetPlaybackRate(speed as f64 / 100.0);
                    let _ = eng.SetMuted(volume == 0);
                    let _ = eng.SetVolume(volume as f64 / 100.0);
                }
            }
            Cmd::Stop => {
                shutdown_engine(&mut self.active);
                self.last_url.clear();
                self.sc = None;
                self.bridge = None;
                self.cache.clear();
                self.cache_done = false;
                self.last_cap_cur = -1.0;
                self.bridging = false;
                self.loop_wrapped = false;
                self.handoff_start = None;
                self.wrapped_pos_seen = false;
                self.paused = true;
                self.trim_frames = 0;
                trim_process(&self.gpu);
            }
        }
    }
}

fn render_thread(rx: mpsc::Receiver<Cmd>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET);
        windows_sys::Win32::System::Threading::SetThreadPriority(
            windows_sys::Win32::System::Threading::GetCurrentThread(),
            1, // THREAD_PRIORITY_ABOVE_NORMAL
        );

        let Some(gpu) = create_gpu() else {
            return;
        };
        let mut s = RenderState {
            gpu,
            sc: None,
            bridge: None,
            cache: Vec::new(),
            cache_done: false,
            last_cap_cur: -1.0,
            bridging: false,
            loop_wrapped: false,
            handoff_start: None,
            bridge_start: Instant::now(),
            bridge_dur: 0.35,
            bridge_peak_cur: 0.0,
            wrapped_pos_seen: false,
            active: None,
            last_url: String::new(),
            is_still: false,
            trim_frames: 0,
            saved_pos: 0.0,
            wall: 0,
            sw: 1920,
            sh: 1080,
            fit: 0,
            speed: 100,
            volume: 0,
            paused: false,
            last_pts: -1,
        };

        loop {
            while let Ok(cmd) = rx.try_recv() {
                s.handle(cmd);
            }

            if (s.paused && s.last_pts != -1) || s.active.is_none() || s.sc.is_none() {
                if s.paused && s.active.is_some() {
                    match rx.recv_timeout(Duration::from_secs(6)) {
                        Ok(cmd) => s.handle(cmd),
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Some(eng) = &s.active {
                                s.saved_pos = eng.GetCurrentTime();
                            }
                            shutdown_engine(&mut s.active);
                            s.cache.clear();
                            s.cache_done = false;
                            s.last_cap_cur = -1.0;
                            s.bridge = None;
                            trim_process(&s.gpu);
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                } else {
                    match rx.recv() {
                        Ok(cmd) => s.handle(cmd),
                        Err(_) => break,
                    }
                }
                continue;
            }

            let rate = (s.speed.max(25) as f64) / 100.0;

            if s.bridging {
                if let (Some(eng), Some(swap), Some(b)) = (&s.active, &s.sc, &mut s.bridge) {
                    let cur = eng.GetCurrentTime();
                    let elapsed = s.bridge_start.elapsed().as_secs_f64();
                    let b_secs = s.bridge_dur;

                    if !s.wrapped_pos_seen && cur + 0.35 < s.bridge_peak_cur {
                        s.wrapped_pos_seen = true;
                    }
                    if let Some(pts) = tick_video(eng, s.last_pts) {
                        s.last_pts = pts;
                        if b.ensure_live(&s.gpu.device, s.sw, s.sh) {
                            if let Some((src, dst)) = calc_rects(eng, s.sw, s.sh, s.fit) {
                                let bg = MFARGB { rgbRed: 0, rgbGreen: 0, rgbBlue: 0, rgbAlpha: 255 };
                                let border = if s.fit == 1 { Some(&bg as *const _) } else { None };
                                if let Some(tl) = &b.tex_live {
                                    if eng.TransferVideoFrame(tl, Some(&src), &dst, border).is_ok()
                                        && (s.wrapped_pos_seen || cur + 0.35 < s.bridge_peak_cur)
                                    {
                                        s.wrapped_pos_seen = true;
                                        s.loop_wrapped = true;
                                        if s.handoff_start.is_none() {
                                            s.handoff_start = Some(Instant::now());
                                        }
                                    }
                                }
                            }
                        }
                    }

                    let handoff_done = s.handoff_start.map(|h| h.elapsed().as_secs_f64() >= 0.06).unwrap_or(false);
                    if elapsed > 0.90 || (s.loop_wrapped && elapsed >= b_secs && handoff_done) {
                        s.bridging = false;
                        s.loop_wrapped = false;
                        s.wrapped_pos_seen = false;
                        s.handoff_start = None;
                        b.release_work();
                        trim_process(&s.gpu);
                        continue;
                    }

                    let alpha = if let Some(h) = s.handoff_start {
                        if elapsed >= b_secs {
                            (1.0 - (h.elapsed().as_secs_f64() / 0.06)).clamp(0.0, 1.0) as f32
                        } else {
                            (elapsed / b_secs).clamp(0.0, 1.0) as f32
                        }
                    } else {
                        (elapsed / b_secs).clamp(0.0, 1.0) as f32
                    };
                    let ring_t = if s.loop_wrapped {
                        cur.clamp(0.0, 0.38)
                    } else {
                        ((elapsed - b_secs).clamp(0.0, 0.06)) * rate
                    };
                    if b.ensure_live(&s.gpu.device, s.sw, s.sh) && b.ensure_cache_tex(&s.gpu.device, s.sw, s.sh) {
                        if let Some(idx) = cache_idx_at(&s.cache, ring_t) {
                            if b.last_idx != Some(idx) {
                                if let Some(tc) = &b.tex_cache {
                                    if decode_jpeg_to_tex(&b.wic, &s.gpu.ctx, tc, &s.cache[idx].1, s.sw as u32, s.sh as u32) {
                                        b.last_idx = Some(idx);
                                    }
                                }
                            }
                        }
                        if let (Some(srv_live), Some(srv_cache), Ok(back)) = (
                            &b.srv_live,
                            &b.srv_cache,
                            swap.GetBuffer::<ID3D11Texture2D>(0),
                        ) {
                            draw_mix(&s.gpu, b, srv_live, srv_cache, &back, s.sw, s.sh, alpha);
                            let _ = swap.Present(1, DXGI_PRESENT(0));
                        } else {
                            std::thread::sleep(Duration::from_millis(3));
                        }
                    } else {
                        std::thread::sleep(Duration::from_millis(3));
                    }
                    continue;
                } else {
                    s.bridging = false;
                }
            }

            if let (Some(eng), Some(swap)) = (&s.active, &s.sc) {
                if let Some(pts) = tick_video(eng, s.last_pts) {
                    if let (Some((src, dst)), Ok(back)) = (
                        calc_rects(eng, s.sw, s.sh, s.fit),
                        swap.GetBuffer::<ID3D11Texture2D>(0),
                    ) {
                        let bg = MFARGB { rgbRed: 0, rgbGreen: 0, rgbBlue: 0, rgbAlpha: 255 };
                        let border = if s.fit == 1 { Some(&bg as *const _) } else { None };
                        let cur = if !s.is_still { eng.GetCurrentTime() } else { 999.0 };
                        let max_win = 0.36 * rate.max(1.0);
                        let min_step = 0.030 * rate;
                        let max_frames = 12usize;
                        let capture_cache = !s.is_still && !s.cache_done && s.bridge.is_some() && cur <= max_win + 0.1;
                        if capture_cache {
                            if let Some(b) = &mut s.bridge {
                                if eng.TransferVideoFrame(&back, Some(&src), &dst, border).is_ok() {
                                    if s.cache.len() < max_frames && cur <= max_win {
                                        if s.last_cap_cur < 0.0 || (cur - s.last_cap_cur) >= min_step {
                                            let wic = b.wic.clone();
                                            if let Some(stg) = b.ensure_staging(&s.gpu.device, s.sw, s.sh) {
                                                s.gpu.ctx.CopyResource(stg, &back);
                                                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                                                if s.gpu.ctx.Map(stg, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_ok() {
                                                    if let Some(jpg) = encode_bgra_jpeg(&wic, mapped.pData as *const u8, mapped.RowPitch, s.sw as u32, s.sh as u32) {
                                                        s.cache.push((cur, jpg));
                                                        s.last_cap_cur = cur;
                                                    }
                                                    s.gpu.ctx.Unmap(stg, 0);
                                                }
                                            }
                                        }
                                    } else if !s.cache.is_empty() {
                                        s.cache_done = true;
                                        b.release_work();
                                        trim_process(&s.gpu);
                                    }
                                    s.last_pts = pts;
                                    let _ = swap.Present(1, DXGI_PRESENT(0));
                                    if s.paused {
                                        let _ = eng.Pause();
                                        trim_process(&s.gpu);
                                    }
                                }
                                continue;
                            }
                        }

                        if eng.TransferVideoFrame(&back, Some(&src), &dst, border).is_ok() {
                            s.last_pts = pts;
                            let dur = eng.GetDuration();
                            if !s.is_still && s.cache_done && !s.cache.is_empty() && !s.paused && dur.is_finite() && dur > 0.9 && cur > 0.45 {
                                let b_secs = ((dur / rate) * 0.22).min(0.35);
                                if dur - cur <= b_secs * rate {
                                    if let Some(b) = &mut s.bridge {
                                        if b.ensure_live(&s.gpu.device, s.sw, s.sh) {
                                            if let Some(tl) = &b.tex_live {
                                                s.gpu.ctx.CopyResource(tl, &back);
                                            }
                                            s.bridging = true;
                                            s.loop_wrapped = false;
                                            s.wrapped_pos_seen = false;
                                            s.handoff_start = None;
                                            s.bridge_start = Instant::now();
                                            s.bridge_dur = b_secs;
                                            s.bridge_peak_cur = cur;
                                        }
                                    }
                                }
                            }
                            let _ = swap.Present(1, DXGI_PRESENT(0));
                            if s.is_still {
                                shutdown_engine(&mut s.active);
                                trim_process(&s.gpu);
                            } else if s.paused {
                                let _ = eng.Pause();
                                trim_process(&s.gpu);
                            } else {
                                s.trim_frames = s.trim_frames.saturating_add(1);
                                if s.trim_frames == 1 || s.trim_frames == 60 || s.trim_frames % 120 == 0 {
                                    trim_process(&s.gpu);
                                }
                            }
                        }
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(3));
                }
            }
        }
        shutdown_engine(&mut s.active);
    }
}
