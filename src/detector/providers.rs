//! ETW providers and event IDs used by the detector.
//!
//! IDs and field names were checked against the Windows 10 (18990) provider
//! manifests. Payload fields are decoded by name through TDH at run time, so
//! added fields in newer Windows builds do not shift anything.

/// Binary-compatible with the Windows `GUID` structure.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Guid {
    Guid {
        data1,
        data2,
        data3,
        data4,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    KernelProcess,
    Direct3D11,
    Dxgi,
    DxgKrnl,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::KernelProcess,
        Provider::Direct3D11,
        Provider::Dxgi,
        Provider::DxgKrnl,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Provider::KernelProcess => "Microsoft-Windows-Kernel-Process",
            Provider::Direct3D11 => "Microsoft-Windows-Direct3D11",
            Provider::Dxgi => "Microsoft-Windows-DXGI",
            Provider::DxgKrnl => "Microsoft-Windows-DxgKrnl",
        }
    }

    pub const fn guid(self) -> Guid {
        match self {
            Provider::KernelProcess => guid(
                0x22fb2cd6,
                0x0e7b,
                0x422b,
                [0xa0, 0xc7, 0x2f, 0xad, 0x1f, 0xd0, 0xe7, 0x16],
            ),
            Provider::Direct3D11 => guid(
                0xdb6f6ddb,
                0xac77,
                0x4e88,
                [0x82, 0x53, 0x81, 0x9d, 0xf9, 0xbb, 0xf1, 0x40],
            ),
            Provider::Dxgi => guid(
                0xca11c036,
                0x0102,
                0x4a2d,
                [0xa6, 0xad, 0xf0, 0x3c, 0xfe, 0xd5, 0xd3, 0xc9],
            ),
            Provider::DxgKrnl => guid(
                0x802ec45a,
                0x1e99,
                0x4b83,
                [0x99, 0x20, 0x87, 0xc9, 0x82, 0x77, 0xba, 0x9d],
            ),
        }
    }

    pub fn from_guid(id: Guid) -> Option<Provider> {
        Self::ALL.into_iter().find(|p| p.guid() == id)
    }

    /// Keyword mask passed to `EnableTraceEx2` (match-any).
    pub const fn keywords(self) -> u64 {
        match self {
            Provider::KernelProcess => 0x10, // WINEVENT_KEYWORD_PROCESS
            Provider::Direct3D11 => 0x2,     // Devices
            Provider::Dxgi => 0x1,           // Objects
            Provider::DxgKrnl => 0x840,      // Resource | LongHaul
        }
    }

    /// Only these IDs are requested, which keeps DxgKrnl's volume out of user mode.
    pub const fn event_ids(self) -> &'static [u16] {
        match self {
            Provider::KernelProcess => &[1, 2], // ProcessStart, ProcessStop
            Provider::Direct3D11 => &[3, 4],    // DeviceStart, DeviceStop
            Provider::Dxgi => &[10],            // SwapChain Start
            Provider::DxgKrnl => &[27, 28],     // Device Start, Device Stop
        }
    }
}
