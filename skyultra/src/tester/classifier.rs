//! Event source classification.
//!
//! Windows maps the macOS CGEvent fields used by the original tester onto
//! Win32 equivalents:
//!   * `f41` <- `LLMHF_INJECTED | LLKHF_INJECTED` (and the LOWER_IL bit)
//!   * `f87` <- Raw Input device handle (`hDevice`, 0 when absent)
//!   * `f42` <- `dwExtraInfo`
//!   * `f45` <- synthetic state id: 1 = Raw Input hardware HID, 0 = combined/injected

pub type Rgb = (f32, f32, f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    HardwarePass,
    SyntheticInjected,
    SuspiciousNoDevice,
    SuspiciousUserData,
    NeutralInfo,
    NonEventAction,
}

impl Verdict {
    /// Spec tag shown in [...], banner and log lines (kept in the spec's Chinese
    /// form in both UI languages, exactly like the original tester).
    pub fn tag(self) -> &'static str {
        match self {
            Verdict::HardwarePass => "✅硬件/放行",
            Verdict::SyntheticInjected => "🚨合成/告警",
            Verdict::SuspiciousNoDevice => "⚠️异常/无f87",
            Verdict::SuspiciousUserData => "⚠️带f42标记",
            Verdict::NeutralInfo => "ℹ️常规事件",
            Verdict::NonEventAction => "⚡无事件/AX",
        }
    }

    pub fn log_color(self) -> Rgb {
        match self {
            Verdict::HardwarePass => (0.36, 0.90, 0.54),
            Verdict::SyntheticInjected => (1.00, 0.42, 0.42),
            Verdict::SuspiciousNoDevice => (1.00, 0.72, 0.28),
            Verdict::SuspiciousUserData => (0.98, 0.85, 0.35),
            Verdict::NeutralInfo => (0.68, 0.82, 0.98),
            Verdict::NonEventAction => (0.86, 0.56, 1.00),
        }
    }

    pub fn dot_color(self) -> Rgb {
        match self {
            Verdict::HardwarePass => (0.20, 0.84, 0.45),
            Verdict::SyntheticInjected => (0.96, 0.28, 0.28),
            Verdict::SuspiciousNoDevice => (0.98, 0.62, 0.16),
            Verdict::SuspiciousUserData => (0.96, 0.80, 0.20),
            Verdict::NeutralInfo => (0.38, 0.68, 0.98),
            Verdict::NonEventAction => (0.86, 0.56, 1.00),
        }
    }

    pub fn banner_bg(self) -> Rgb {
        match self {
            Verdict::HardwarePass => (0.08, 0.24, 0.14),
            Verdict::SyntheticInjected => (0.30, 0.09, 0.09),
            Verdict::SuspiciousNoDevice => (0.28, 0.18, 0.06),
            Verdict::SuspiciousUserData => (0.26, 0.22, 0.07),
            Verdict::NeutralInfo => NEUTRAL_BG,
            Verdict::NonEventAction => (0.22, 0.11, 0.30),
        }
    }

    pub fn banner_border(self) -> Rgb {
        match self {
            Verdict::NeutralInfo => NEUTRAL_BORDER,
            other => other.dot_color(),
        }
    }

    pub fn all() -> [Verdict; 6] {
        [
            Verdict::HardwarePass,
            Verdict::SyntheticInjected,
            Verdict::SuspiciousNoDevice,
            Verdict::SuspiciousUserData,
            Verdict::NeutralInfo,
            Verdict::NonEventAction,
        ]
    }
}

/// Border colour of the neutral verdict banner (banner initial / cleared state).
pub const NEUTRAL_BORDER: Rgb = (0.30, 0.30, 0.30);
/// Background colour of the neutral verdict banner.
pub const NEUTRAL_BG: Rgb = (0.12, 0.14, 0.19);
/// System log line colour.
pub const SYSLOG_GRAY: Rgb = (0.72, 0.72, 0.72);

/// Result of classifying one input event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Classification {
    pub verdict: Verdict,
    pub source_label: String,
    pub source_verdict: &'static str,
}

impl Classification {
    pub fn non_event_action() -> Classification {
        Classification {
            verdict: Verdict::NonEventAction,
            source_label: "无前置键鼠事件(AX 触发)".to_string(),
            source_verdict: "无事件",
        }
    }
}

/// SkyUltra's own VHID relay tag (`winbridge/vhid.rs` `RELAY_EXTRA_INFO`, ASCII
/// "SKYR"): Interception stroke `information` -> `dwExtraInfo` / `f42` on every
/// event this product relays. On macOS the equivalent signal is `f87` belonging
/// to the virtual HID device (sd_event_tap.m `isVHIDOrigin`); a relayed event is
/// virtual-hardware output and passes as hardware bound for the same verdict
/// (`✅硬件/放行`), with the tag still visible in the log's extra/userData column.
pub const RELAY_EXTRA_INFO: u64 = 0x5259_4B53;

/// Classification mirrors PR17 `TesterForm.Classify` on top of the macOS
/// `EventClassifier` verdict model.
///
/// * `f41`  injected flags (non-zero => synthetic injection)
/// * `f87`  Raw Input `hDevice` (0 with no injected flag => suspicious on primary events)
/// * `f42`  `dwExtraInfo`
/// * `primary` true for clicks / key-downs (events a human can really produce)
/// * `synth_owner` who is believed to be calling SendInput right now (`name`, `pid`)
pub fn classify(
    f41: u32,
    f87: u64,
    f42: u64,
    primary: bool,
    synth_owner: Option<(&str, Option<i64>)>,
) -> Classification {
    if f41 != 0 {
        return Classification {
            verdict: Verdict::SyntheticInjected,
            source_label: synthetic_label(f41, synth_owner),
            source_verdict: "告警(f41!=0)",
        };
    }
    if f87 == 0 {
        return if primary {
            Classification {
                verdict: Verdict::SuspiciousNoDevice,
                source_label: "疑似伪造(f41=0,无硬件设备ID)".to_string(),
                source_verdict: "告警(无硬件设备ID)",
            }
        } else {
            Classification {
                verdict: Verdict::NeutralInfo,
                source_label: "系统事件(f41=0,f87=0)".to_string(),
                source_verdict: "非主检类型",
            }
        };
    }
    if f42 == RELAY_EXTRA_INFO {
        // Own VHID relay output (Windows stand-in for the virtual device id).
        return Classification {
            verdict: Verdict::HardwarePass,
            source_label: "硬件HID".to_string(),
            source_verdict: "放行(硬件事件)",
        };
    }
    if f42 != 0 {
        return Classification {
            verdict: Verdict::SuspiciousUserData,
            source_label: "硬件/含标记(f42!=0)".to_string(),
            source_verdict: "放行但含userData",
        };
    }
    Classification {
        verdict: Verdict::HardwarePass,
        source_label: "硬件HID".to_string(),
        source_verdict: "放行(硬件事件)",
    }
}

fn synthetic_label(f41: u32, synth_owner: Option<(&str, Option<i64>)>) -> String {
    match synth_owner {
        Some((name, Some(pid))) if !name.is_empty() => format!("合成注入:{name}(pid={pid})"),
        Some((name, None)) if !name.is_empty() => format!("合成注入:{name}"),
        Some((_, Some(pid))) => format!("合成注入:INJECTED(pid={pid})"),
        _ => format!("合成注入:{}", injected_flag_tag(f41)),
    }
}

/// PR17 injected flag tag: LOWER_IL_INJECTED (0x2) is reported ahead of INJECTED (0x1).
pub fn injected_flag_tag(f41: u32) -> &'static str {
    if f41 & 0x2 != 0 {
        "LOWER_IL_INJECTED"
    } else if f41 & 0x1 != 0 {
        "INJECTED"
    } else {
        "INJECTED"
    }
}

/// `0x%llx` device id formatting (`0` -> `0x0`).
pub fn format_device_id(hdevice: u64) -> String {
    format!("0x{hdevice:x}")
}

/// `dwExtraInfo` / `f42` formatting: `0` stays decimal `0`, else hex.
pub fn format_user_data(extra: u64) -> String {
    if extra == 0 {
        "0".to_string()
    } else {
        format!("0x{extra:x}")
    }
}

/// `ProcessResolver.stateIDDescription`: 1 -> `1(HID)`, 0 -> `0(Combined)`,
/// -1 -> `-1(Private)`, anything else stays numeric.
pub fn state_id_description(f45: i32) -> String {
    match f45 {
        1 => "1(HID)".to_string(),
        0 => "0(Combined)".to_string(),
        -1 => "-1(Private)".to_string(),
        n => n.to_string(),
    }
}

/// Synthetic `f45` value for a classified event: hardware HID => 1, else 0.
pub fn synthetic_state_id(f41: u32, f87: u64) -> i32 {
    if f41 == 0 && f87 != 0 {
        1
    } else {
        0
    }
}

/// Map raw hook injected flags to `f41` (bit0 = INJECTED, bit1 = LOWER_IL_INJECTED both
/// keep the same meaning as the Win32 documented flag bits).
pub fn f41_from_flags(injected_flag: bool, lower_il_flag: bool) -> u32 {
    let mut v = 0u32;
    if injected_flag {
        v |= 0x1;
    }
    if lower_il_flag {
        v |= 0x2;
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injected_pid_label() {
        let c = classify(0x1, 0x1234, 0, true, Some(("SkyUltra", Some(4321))));
        assert_eq!(c.verdict, Verdict::SyntheticInjected);
        assert_eq!(c.source_label, "合成注入:SkyUltra(pid=4321)");
        assert_eq!(c.source_verdict, "告警(f41!=0)");
        assert_eq!(c.verdict.tag(), "🚨合成/告警");
    }

    #[test]
    fn injected_without_owner_uses_tag() {
        let c = classify(0x1, 0x1234, 0, true, None);
        assert_eq!(c.source_label, "合成注入:INJECTED");
        let c2 = classify(0x2, 0, 0, true, None);
        assert_eq!(c2.source_label, "合成注入:LOWER_IL_INJECTED");
        let c3 = classify(0x1, 0, 0, true, Some(("", Some(77))));
        assert_eq!(c3.source_label, "合成注入:INJECTED(pid=77)");
        let c4 = classify(0x1, 0, 0, true, Some(("X", None)));
        assert_eq!(c4.source_label, "合成注入:X");
        let c5 = classify(0x1, 0, 0, true, Some(("", None)));
        assert_eq!(c5.source_label, "合成注入:INJECTED");
    }

    #[test]
    fn injected_ignores_device_and_extra() {
        let c = classify(0x1, 0, 0xdead, false, None);
        assert_eq!(c.verdict, Verdict::SyntheticInjected);
        assert_eq!(c.source_verdict, "告警(f41!=0)");
    }

    #[test]
    fn no_device_primary_is_suspicious() {
        let c = classify(0, 0, 0, true, None);
        assert_eq!(c.verdict, Verdict::SuspiciousNoDevice);
        assert_eq!(c.source_label, "疑似伪造(f41=0,无硬件设备ID)");
        assert_eq!(c.source_verdict, "告警(无硬件设备ID)");
        assert_eq!(c.verdict.tag(), "⚠️异常/无f87");
    }

    #[test]
    fn no_device_non_primary_is_neutral() {
        let c = classify(0, 0, 0, false, None);
        assert_eq!(c.verdict, Verdict::NeutralInfo);
        assert_eq!(c.source_label, "系统事件(f41=0,f87=0)");
        assert_eq!(c.source_verdict, "非主检类型");
        assert_eq!(c.verdict.tag(), "ℹ️常规事件");
    }

    #[test]
    fn no_device_non_primary_with_extra_still_neutral() {
        let c = classify(0, 0, 0xabc, false, None);
        assert_eq!(c.verdict, Verdict::NeutralInfo);
    }

    #[test]
    fn hardware_with_extra_is_flagged_but_passes() {
        let c = classify(0, 0xffff1234, 0xabc, true, None);
        assert_eq!(c.verdict, Verdict::SuspiciousUserData);
        assert_eq!(c.source_label, "硬件/含标记(f42!=0)");
        assert_eq!(c.source_verdict, "放行但含userData");
        assert_eq!(c.verdict.tag(), "⚠️带f42标记");
    }

    #[test]
    fn hardware_clean_passes() {
        let c = classify(0, 0xffff1234, 0, true, None);
        assert_eq!(c.verdict, Verdict::HardwarePass);
        assert_eq!(c.source_label, "硬件HID");
        assert_eq!(c.source_verdict, "放行(硬件事件)");
        assert_eq!(c.verdict.tag(), "✅硬件/放行");
    }

    #[test]
    fn own_vhid_relay_tag_passes_as_hardware() {
        // O-9: the product's own relay tag on a hardware-level event is the virtual
        // HID device's output (macOS: VHID f87) -> same HardwarePass verdict.
        let c = classify(0, 0x1004e, RELAY_EXTRA_INFO, true, None);
        assert_eq!(c.verdict, Verdict::HardwarePass);
        assert_eq!(c.source_label, "硬件HID");
        assert_eq!(c.source_verdict, "放行(硬件事件)");
        assert_eq!(c.verdict.tag(), "✅硬件/放行");
        // Injected still wins, and a foreign extra-info value stays flagged.
        let inj = classify(1, 0x1004e, RELAY_EXTRA_INFO, true, None);
        assert_eq!(inj.verdict, Verdict::SyntheticInjected);
        let foreign = classify(0, 0x1004e, 0x1234, true, None);
        assert_eq!(foreign.verdict, Verdict::SuspiciousUserData);
        // No device handle still wins over the tag (never seen from the relay).
        let nodev = classify(0, 0, RELAY_EXTRA_INFO, true, None);
        assert_eq!(nodev.verdict, Verdict::SuspiciousNoDevice);
    }

    #[test]
    fn non_event_const() {
        let c = Classification::non_event_action();
        assert_eq!(c.verdict, Verdict::NonEventAction);
        assert_eq!(c.source_verdict, "无事件");
        assert_eq!(c.verdict.tag(), "⚡无事件/AX");
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(format_device_id(0), "0x0");
        assert_eq!(format_device_id(0xAB12), "0xab12");
        assert_eq!(format_user_data(0), "0");
        assert_eq!(format_user_data(0x10), "0x10");
        assert_eq!(state_id_description(1), "1(HID)");
        assert_eq!(state_id_description(0), "0(Combined)");
        assert_eq!(state_id_description(-1), "-1(Private)");
        assert_eq!(state_id_description(7), "7");
    }

    #[test]
    fn flags_and_state_id() {
        assert_eq!(f41_from_flags(false, false), 0);
        assert_eq!(f41_from_flags(true, false), 1);
        assert_eq!(f41_from_flags(false, true), 2);
        assert_eq!(f41_from_flags(true, true), 3);
        assert_eq!(synthetic_state_id(0, 0x99), 1);
        assert_eq!(synthetic_state_id(1, 0), 0);
        assert_eq!(synthetic_state_id(0, 0), 0);
    }

    #[test]
    fn verdict_colors_and_tags_present() {
        for v in Verdict::all() {
            assert!(!v.tag().is_empty());
            for (r, g, b) in [v.log_color(), v.dot_color(), v.banner_bg(), v.banner_border()] {
                assert!((0.0..=1.0).contains(&r));
                assert!((0.0..=1.0).contains(&g));
                assert!((0.0..=1.0).contains(&b));
            }
        }
        assert_eq!(Verdict::NeutralInfo.banner_bg(), NEUTRAL_BG);
        assert_eq!(Verdict::NeutralInfo.banner_border(), NEUTRAL_BORDER);
        assert_eq!(Verdict::HardwarePass.banner_border(), Verdict::HardwarePass.dot_color());
    }
}
