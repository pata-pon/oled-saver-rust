pub static CATALOG: &[(&str, &[u8; 16384])] = &[
    ("lucide:cpu", include_bytes!("../../../assets/rendered-icons/lucide_cpu.bgra")),
    ("lucide:gpu", include_bytes!("../../../assets/rendered-icons/lucide_gpu.bgra")),
    ("lucide:memory-stick", include_bytes!("../../../assets/rendered-icons/lucide_memory-stick.bgra")),
    ("lucide:fan", include_bytes!("../../../assets/rendered-icons/lucide_fan.bgra")),
    ("lucide:circuit-board", include_bytes!("../../../assets/rendered-icons/lucide_circuit-board.bgra")),
    ("lucide:gauge", include_bytes!("../../../assets/rendered-icons/lucide_gauge.bgra")),
    ("lucide:monitor", include_bytes!("../../../assets/rendered-icons/lucide_monitor.bgra")),
    ("lucide:activity", include_bytes!("../../../assets/rendered-icons/lucide_activity.bgra")),
    ("phosphor:cpu", include_bytes!("../../../assets/rendered-icons/phosphor_cpu.bgra")),
    ("phosphor:graphics-card", include_bytes!("../../../assets/rendered-icons/phosphor_graphics-card.bgra")),
    ("phosphor:memory", include_bytes!("../../../assets/rendered-icons/phosphor_memory.bgra")),
    ("phosphor:fan", include_bytes!("../../../assets/rendered-icons/phosphor_fan.bgra")),
    ("phosphor:gauge", include_bytes!("../../../assets/rendered-icons/phosphor_gauge.bgra")),
    ("phosphor:speedometer", include_bytes!("../../../assets/rendered-icons/phosphor_speedometer.bgra")),
    ("phosphor:monitor", include_bytes!("../../../assets/rendered-icons/phosphor_monitor.bgra")),
    ("phosphor:hard-drives", include_bytes!("../../../assets/rendered-icons/phosphor_hard-drives.bgra")),
    ("tabler:cpu", include_bytes!("../../../assets/rendered-icons/tabler_cpu.bgra")),
    ("tabler:gpu", include_bytes!("../../../assets/rendered-icons/tabler_gpu.bgra")),
    ("tabler:memory", include_bytes!("../../../assets/rendered-icons/tabler_memory.bgra")),
    ("tabler:device-desktop", include_bytes!("../../../assets/rendered-icons/tabler_device-desktop.bgra")),
    ("tabler:temperature", include_bytes!("../../../assets/rendered-icons/tabler_temperature.bgra")),
    ("tabler:activity", include_bytes!("../../../assets/rendered-icons/tabler_activity.bgra")),
    ("tabler:server", include_bytes!("../../../assets/rendered-icons/tabler_server.bgra")),
    ("iconoir:cpu", include_bytes!("../../../assets/rendered-icons/iconoir_cpu.bgra")),
    ("iconoir:electronics-chip", include_bytes!("../../../assets/rendered-icons/iconoir_electronics-chip.bgra")),
    ("iconoir:computer", include_bytes!("../../../assets/rendered-icons/iconoir_computer.bgra")),
    ("iconoir:server", include_bytes!("../../../assets/rendered-icons/iconoir_server.bgra")),
    ("iconoir:temperature-high", include_bytes!("../../../assets/rendered-icons/iconoir_temperature-high.bgra")),
    ("iconoir:activity", include_bytes!("../../../assets/rendered-icons/iconoir_activity.bgra")),
    ("iconoir:pc-check", include_bytes!("../../../assets/rendered-icons/iconoir_pc-check.bgra")),
    ("iconoir:electronics-transistor", include_bytes!("../../../assets/rendered-icons/iconoir_electronics-transistor.bgra")),
];

pub fn mask_for(key: &str) -> Option<&'static [u8; 16384]> {
    CATALOG.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, m)| *m)
}

