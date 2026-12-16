//! Platform-independent event decoding.

use super::providers::Provider;

/// Named access to an event's payload. Implemented with TDH on Windows and
/// with plain maps in tests.
pub trait Fields {
    /// Integer or pointer-sized field.
    fn uint(&self, name: &str) -> Option<u64>;
    fn text(&self, name: &str) -> Option<String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GraphicsKind {
    /// `d3d11.dll` logged the creation of an `ID3D11Device`.
    D3d11DeviceCreated,
    D3d11DeviceDestroyed,
    /// DXGI logged a swap chain. Related to Direct3D, not proof of a device.
    DxgiSwapChainCreated,
    /// Kernel graphics device lifecycle. Not proof of any Direct3D call.
    KernelDeviceStart,
    KernelDeviceStop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    GraphicsDeviceLifecycle,
    Direct3DRelated,
    ConfirmedD3d11Device,
}

impl GraphicsKind {
    pub fn evidence(self) -> Evidence {
        match self {
            GraphicsKind::D3d11DeviceCreated => Evidence::ConfirmedD3d11Device,
            GraphicsKind::D3d11DeviceDestroyed | GraphicsKind::DxgiSwapChainCreated => {
                Evidence::Direct3DRelated
            }
            GraphicsKind::KernelDeviceStart | GraphicsKind::KernelDeviceStop => {
                Evidence::GraphicsDeviceLifecycle
            }
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GraphicsKind::D3d11DeviceCreated => "Confirmed Direct3D 11 device creation",
            GraphicsKind::D3d11DeviceDestroyed => "Direct3D-related event: D3D11 device destroyed",
            GraphicsKind::DxgiSwapChainCreated => "Direct3D-related event: DXGI swap chain",
            GraphicsKind::KernelDeviceStart => {
                "Graphics device lifecycle event: kernel device start"
            }
            GraphicsKind::KernelDeviceStop => "Graphics device lifecycle event: kernel device stop",
        }
    }
}

/// `timestamp` is a Windows FILETIME (100 ns ticks since 1601-01-01 UTC).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetectorEvent {
    ProcessStart {
        pid: u32,
        image: String,
        timestamp: u64,
    },
    ProcessStop {
        pid: u32,
        timestamp: u64,
    },
    Graphics {
        pid: u32,
        kind: GraphicsKind,
        object: u64,
        timestamp: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingField(pub &'static str);

/// Decode one event. `Ok(None)` means the event is not one the detector uses.
///
/// `header_pid` is the process that logged the event. Kernel-Process events
/// describe another process, so their PID comes from the payload. DxgKrnl's
/// `hProcessId` is a kernel handle, not a PID, and is deliberately ignored.
pub fn parse(
    provider: Provider,
    id: u16,
    header_pid: u32,
    timestamp: u64,
    fields: &dyn Fields,
) -> Result<Option<DetectorEvent>, MissingField> {
    let uint = |name: &'static str| fields.uint(name).ok_or(MissingField(name));
    let graphics = |kind, field: &'static str| {
        Ok(Some(DetectorEvent::Graphics {
            pid: header_pid,
            kind,
            object: uint(field)?,
            timestamp,
        }))
    };
    match (provider, id) {
        (Provider::KernelProcess, 1) => Ok(Some(DetectorEvent::ProcessStart {
            pid: uint("ProcessID")? as u32,
            image: fields.text("ImageName").ok_or(MissingField("ImageName"))?,
            timestamp,
        })),
        (Provider::KernelProcess, 2) => Ok(Some(DetectorEvent::ProcessStop {
            pid: uint("ProcessID")? as u32,
            timestamp,
        })),
        (Provider::Direct3D11, 3) => graphics(GraphicsKind::D3d11DeviceCreated, "pID3D11Device"),
        (Provider::Direct3D11, 4) => graphics(GraphicsKind::D3d11DeviceDestroyed, "pID3D11Device"),
        (Provider::Dxgi, 10) => graphics(GraphicsKind::DxgiSwapChainCreated, "pIDXGISwapChain"),
        (Provider::DxgKrnl, 27) => graphics(GraphicsKind::KernelDeviceStart, "hDevice"),
        (Provider::DxgKrnl, 28) => graphics(GraphicsKind::KernelDeviceStop, "hDevice"),
        _ => Ok(None),
    }
}
