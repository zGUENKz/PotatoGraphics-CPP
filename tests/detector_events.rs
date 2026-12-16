use potato_graphics::detector::events::{parse, DetectorEvent, Fields, GraphicsKind, MissingField};
use potato_graphics::detector::providers::{Guid, Provider};
use potato_graphics::detector::{DetectorError, Evidence};

#[derive(Default)]
struct Map {
    uints: Vec<(&'static str, u64)>,
    image: Option<&'static str>,
}

impl Fields for Map {
    fn uint(&self, name: &str) -> Option<u64> {
        self.uints.iter().find(|f| f.0 == name).map(|f| f.1)
    }
    fn text(&self, name: &str) -> Option<String> {
        (name == "ImageName")
            .then(|| self.image.map(str::to_owned))
            .flatten()
    }
}

#[test]
fn process_start_uses_payload_pid_not_header_pid() {
    let fields = Map {
        uints: vec![("ProcessID", 42)],
        image: Some(r"\Device\X\a.exe"),
    };
    let event = parse(Provider::KernelProcess, 1, 999, 7, &fields).unwrap();
    assert_eq!(
        event,
        Some(DetectorEvent::ProcessStart {
            pid: 42,
            image: r"\Device\X\a.exe".into(),
            timestamp: 7
        })
    );
}

#[test]
fn process_stop() {
    let fields = Map {
        uints: vec![("ProcessID", 42)],
        image: None,
    };
    let event = parse(Provider::KernelProcess, 2, 999, 8, &fields).unwrap();
    assert_eq!(
        event,
        Some(DetectorEvent::ProcessStop {
            pid: 42,
            timestamp: 8
        })
    );
}

#[test]
fn graphics_events_use_header_pid_and_object() {
    let cases = [
        (
            Provider::Direct3D11,
            3,
            "pID3D11Device",
            GraphicsKind::D3d11DeviceCreated,
        ),
        (
            Provider::Direct3D11,
            4,
            "pID3D11Device",
            GraphicsKind::D3d11DeviceDestroyed,
        ),
        (
            Provider::Dxgi,
            10,
            "pIDXGISwapChain",
            GraphicsKind::DxgiSwapChainCreated,
        ),
        (
            Provider::DxgKrnl,
            27,
            "hDevice",
            GraphicsKind::KernelDeviceStart,
        ),
        (
            Provider::DxgKrnl,
            28,
            "hDevice",
            GraphicsKind::KernelDeviceStop,
        ),
    ];
    for (provider, id, field, kind) in cases {
        let fields = Map {
            uints: vec![(field, 0xabc), ("hProcessId", 1234)],
            image: None,
        };
        assert_eq!(
            parse(provider, id, 42, 9, &fields).unwrap(),
            Some(DetectorEvent::Graphics {
                pid: 42,
                kind,
                object: 0xabc,
                timestamp: 9
            })
        );
    }
}

#[test]
fn only_the_d3d11_runtime_event_confirms_a_device() {
    assert_eq!(
        GraphicsKind::D3d11DeviceCreated.evidence(),
        Evidence::ConfirmedD3d11Device
    );
    for kind in [
        GraphicsKind::D3d11DeviceDestroyed,
        GraphicsKind::DxgiSwapChainCreated,
        GraphicsKind::KernelDeviceStart,
        GraphicsKind::KernelDeviceStop,
    ] {
        assert_ne!(kind.evidence(), Evidence::ConfirmedD3d11Device);
        assert!(!kind.label().starts_with("Confirmed"));
    }
}

#[test]
fn unknown_event_is_ignored_and_missing_field_is_an_error() {
    let empty = Map::default();
    assert_eq!(parse(Provider::DxgKrnl, 29, 1, 1, &empty), Ok(None));
    assert_eq!(
        parse(Provider::DxgKrnl, 27, 1, 1, &empty),
        Err(MissingField("hDevice"))
    );
    let no_image = Map {
        uints: vec![("ProcessID", 1)],
        image: None,
    };
    assert_eq!(
        parse(Provider::KernelProcess, 1, 1, 1, &no_image),
        Err(MissingField("ImageName"))
    );
}

#[test]
fn providers_are_identified_by_guid() {
    for provider in Provider::ALL {
        assert_eq!(Provider::from_guid(provider.guid()), Some(provider));
        assert!(!provider.event_ids().is_empty() && provider.event_ids().len() <= 4);
        assert_ne!(provider.keywords(), 0);
    }
    let other = Guid {
        data1: 1,
        data2: 2,
        data3: 3,
        data4: [0; 8],
    };
    assert_eq!(Provider::from_guid(other), None);
    assert_eq!(Provider::DxgKrnl.guid().data1, 0x802ec45a);
}

#[test]
fn status_codes_map_to_errors() {
    assert_eq!(
        DetectorError::from_status("x", 5),
        DetectorError::AccessDenied { call: "x" }
    );
    assert_eq!(
        DetectorError::from_status("x", 87),
        DetectorError::Api {
            call: "x",
            status: 87
        }
    );
    assert!(DetectorError::from_status("x", 5)
        .to_string()
        .contains("administrator"));
}

#[cfg(not(windows))]
#[test]
fn run_reports_unsupported_off_windows() {
    let result = potato_graphics::detector::run(&Default::default(), Default::default(), |_| {});
    assert_eq!(result, Err(DetectorError::Unsupported));
}
