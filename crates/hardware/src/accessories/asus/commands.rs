use super::*;
type Packets = Vec<Vec<u8>>;

// Validate the entire transaction before touching the device. A profile switch
// is always a standalone operation, followed by a fresh read of the new slot.
pub(super) fn commands(d: &Device, old: &Config, new: &Config) -> Result<Packets> {
    let mouse = d.kind == "mouse";
    let has = |cap| d.capabilities.contains(&cap);
    let mut out = vec![];
    if !has("profiles") || new.profile >= d.profiles {
        return Err(INVALID.into());
    }
    if old.profile != new.profile {
        if new
            != &(Config {
                profile: new.profile,
                ..old.clone()
            })
        {
            return Err("Switch profiles separately.".into());
        }
        return Ok(if mouse {
            vec![vec![0x50, 2, new.profile], vec![0x50, 3]]
        } else {
            vec![vec![0x51, 0, 0, 0, new.profile]]
        });
    }
    if old.low != new.low && (!has("threshold") || !new.low.is_some_and(|n| n <= 50 && n % 10 == 0))
    {
        return Err(INVALID.into());
    }
    if old.sleep != new.sleep || old.low != new.low {
        let sleep = if new.sleep == 0 {
            255
        } else {
            SLEEP.iter().position(|&n| n == new.sleep).ok_or(INVALID)? as u8
        };
        if mouse {
            out.push(vec![0x51, 0x37, 0, 0, sleep, 0, new.low.ok_or(INVALID)?]);
        } else {
            if old.sleep != new.sleep {
                out.push(vec![0x51, 0x38, 0, 0, sleep])
            }
            if old.low != new.low {
                out.push(vec![0x51, 0x37, 0, 0, new.low.ok_or(INVALID)?])
            }
        }
    }
    if old.mouse != new.mouse {
        if !mouse {
            return Err(INVALID.into());
        }
        let (a, b) = (
            old.mouse.as_ref().ok_or(INVALID)?,
            new.mouse.as_ref().ok_or(INVALID)?,
        );
        if !(2..=4).contains(&b.dpi.len()) || b.active == 0 || b.active as usize > b.dpi.len() {
            return Err(INVALID.into());
        }
        if a.dpi.len() != b.dpi.len() {
            out.push(vec![0x51, 0x31, 10, 0, b.dpi.len() as u8])
        }
        for (i, &v) in b.dpi.iter().enumerate() {
            if !(100..=42000).contains(&v) || v % 50 != 0 {
                return Err("DPI must be 100–42000 in steps of 50.".into());
            }
            if a.dpi.get(i) != Some(&v) || a.dpi.len() != b.dpi.len() {
                let [lo, hi] = ((v / 50 - 1) as u16).to_le_bytes();
                out.push(vec![0x51, 0x31, i as u8, 0, lo, hi]);
            }
        }
        if a.active != b.active {
            out.push(vec![0x51, 0x31, 9, 0, b.active])
        }
        if a.polling != b.polling {
            out.push(vec![
                0x51,
                0x31,
                4,
                0,
                POLLING
                    .iter()
                    .position(|&n| n == b.polling)
                    .ok_or(INVALID)? as u8,
            ])
        }
        if a.lift != b.lift || a.snapping != b.snapping {
            if !has("sensor") || b.lift > 1 {
                return Err(INVALID.into());
            }
            if a.lift != b.lift {
                out.push(vec![0x51, 0x35, 255, 0, 255, b.lift])
            }
            if a.snapping != b.snapping {
                out.push(vec![0x51, 0x31, 6, 0, b.snapping as u8])
            }
        }
    }
    if new.light != old.light {
        let l = new.light.as_ref().ok_or(INVALID)?;
        if l.speed > 2 || l.brightness > 100 {
            return Err(INVALID.into());
        }
        let [r, g, b] = l.color;
        if l.effect == "Per key" {
            if !has("perKey") || l.keys.len() != LEDS.len() {
                return Err(INVALID.into());
            }
            for (ids, colors) in LEDS.chunks(14).zip(l.keys.chunks(14)) {
                let mut packet = vec![0xc0, 0x81, ids.len() as u8, 0];
                for (&id, rgb) in ids.iter().zip(colors) {
                    packet.push(id);
                    packet.extend(
                        rgb.iter()
                            .map(|&v| (v as u16 * l.brightness as u16 / 100) as u8),
                    );
                }
                out.push(packet);
            }
        } else {
            if !l.keys.is_empty() {
                return Err(INVALID.into());
            }
            let mode = match l.effect.as_str() {
                "Static" => 0,
                "Breathing" => 1,
                "Cycle" => 2,
                "Reactive" if mouse => 4,
                "Reactive" => 3,
                "Battery" if mouse => 6,
                "Off" if mouse => 240,
                "Wave" if !mouse => 4,
                _ => return Err(INVALID.into()),
            };
            if mouse {
                out.push(vec![0x51, 0x28, 3, 0, mode, l.brightness, r, g, b, 0, 0, 0]);
            } else {
                let speed = [255, 30, 10][l.speed as usize];
                if mode == 4 {
                    out.extend([
                        vec![0x51, 0x2c, 4, 2, speed, l.brightness, 1, 0, 2],
                        vec![0x51, 0x2c, 4, 1],
                        vec![0x51, 0x2c, 4, 0],
                    ]);
                } else {
                    out.push(vec![
                        0x51,
                        0x2c,
                        mode,
                        0,
                        speed,
                        l.brightness,
                        0,
                        0,
                        2,
                        r,
                        g,
                        b,
                    ]);
                }
                out.push(vec![0x50, 0x55]);
            }
        }
    }
    if new.bindings != old.bindings {
        if !has("mapping") || new.bindings.len() > KEY_CODES.len() {
            return Err(INVALID.into());
        }
        let sources: std::collections::BTreeSet<_> =
            old.bindings.keys().chain(new.bindings.keys()).collect();
        for label in sources {
            let to = new.bindings.get(label);
            if to == old.bindings.get(label) {
                continue;
            }
            if mouse {
                // Left click is never a writable source, even for a restored backup.
                let &(_, source) = BUTTONS[1..].iter().find(|v| v.0 == label).ok_or(INVALID)?;
                let dest = match to {
                    None => source,
                    Some(s) => action(s, true).ok_or(INVALID)?,
                };
                let [a, b] = source.to_le_bytes();
                let [c, d] = dest.to_le_bytes();
                out.push(vec![0x51, 0x21, 0, 0, a, b, c, d]);
            } else {
                let index = label.parse::<usize>().map_err(|_| INVALID)?;
                let src = *KEY_CODES.get(index).filter(|&&n| n != 0).ok_or(INVALID)?;
                if let Some(ch) = to.and_then(|s| s.strip_prefix("Ctrl+")) {
                    let key = action(ch, false).filter(|_| ch.len() == 1).ok_or(INVALID)? as u8;
                    out.extend([
                        vec![0x51, 0x18, 2, 0, src],
                        vec![
                            0x53, src, 4, 0, 58, 2, 0, 0, key, 2, 0, 0, key, 1, 0, 0, 58, 1, 0, 0,
                        ],
                        vec![0x53, src, 1, 1, 255, 0, 0, 0],
                    ]);
                } else {
                    let dest = match to {
                        None => src as u16,
                        Some(s) => action(s, false).ok_or(INVALID)?,
                    };
                    let [lo, hi] = dest.to_le_bytes();
                    out.push(vec![0x51, 0x20, src, 0, lo, hi]);
                }
            }
        }
    }
    if (new.oled, new.oled_brightness, new.animation)
        != (old.oled, old.oled_brightness, old.animation)
    {
        if !has("oled") {
            return Err(INVALID.into());
        }
        if new.oled != old.oled {
            out.push(vec![0x69, 0, 0, 0, new.oled.ok_or(INVALID)? as u8])
        }
        if new.oled_brightness != old.oled_brightness {
            out.push(vec![
                0x68,
                0,
                0,
                0,
                new.oled_brightness
                    .filter(|&v| v <= 100 && v % 25 == 0)
                    .ok_or(INVALID)?,
            ])
        }
        if new.animation != old.animation {
            out.push(vec![
                0x61,
                0,
                0,
                0,
                new.animation.filter(|&v| v < 6).ok_or(INVALID)?,
            ])
        }
    }
    if mouse && !out.is_empty() {
        out.push(vec![0x50, 3])
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn device(kind: &'static str) -> Device {
        Device {
            id: "unit".into(),
            kind,
            model: "test".into(),
            connection: "USB",
            revision: String::new(),
            battery: None,
            charging: false,
            capabilities: vec!["profiles", "mapping", "sensor", "oled", "perKey"],
            limits: Limits::default(),
            profiles: 5,
            rules: Rules::default(),
            error: None,
        }
    }
    #[test]
    fn primary_click_and_ranges() {
        let d = device("mouse");
        let old = Config {
            mouse: Some(Mouse {
                dpi: vec![400, 800, 1600, 3200],
                active: 1,
                polling: 500,
                lift: 1,
                snapping: false,
            }),
            ..Default::default()
        };
        assert!(commands(&d, &old, &old).unwrap().is_empty());
        let mut new = old.clone();
        new.bindings.insert("Left click".into(), "A".into());
        assert!(commands(&d, &old, &new).is_err());
        new.bindings.clear();
        for dpi in [0, 110, 42050] {
            new.mouse.as_mut().unwrap().dpi[0] = dpi;
            assert!(commands(&d, &old, &new).is_err());
        }
        new.mouse.as_mut().unwrap().dpi[0] = 1200;
        assert_eq!(
            commands(&d, &old, &new).unwrap(),
            [vec![81, 49, 0, 0, 23, 0], vec![80, 3]]
        );
        new.profile = 2;
        assert!(commands(&d, &old, &new).is_err());
    }
    #[test]
    fn keyboard_leds_and_oled() {
        let d = device("keyboard");
        let old = Config::default();
        let mut new = Config {
            light: Some(Light {
                effect: "Per key".into(),
                brightness: 50,
                color: [0; 3],
                speed: 1,
                keys: vec![[200, 0, 0]; 81],
            }),
            ..Default::default()
        };
        let packets = commands(&d, &old, &new).unwrap();
        assert_eq!(packets.len(), 6);
        assert_eq!(packets[0][..8], [192, 129, 14, 0, 0, 100, 0, 0]);
        assert!(packets.iter().all(|p| p.len() <= 64));
        new.animation = Some(6);
        assert!(commands(&d, &old, &new).is_err());
    }
    #[test]
    fn receiver_slots_and_profiles() {
        let paired = [0x1b65, 0x1a85];
        assert_eq!(model(OMNI, "mi_02&col02", &paired).unwrap().0, KEYBOARD);
        assert_eq!(model(OMNI, "mi_02&col03", &paired).unwrap().0, MOUSE);
        assert!(model(OMNI, "mi_02&col03", &[0x1a85]).is_none());
        assert!(model(0x19b6, "mi_00", &[]).is_none());
        assert_eq!(profile(0, true).unwrap(), 0);
        assert_eq!(profile(6, false).unwrap(), 0);
        assert!(profile(6, true).is_err());
    }
}
